#define _GNU_SOURCE
#include "recorder.h"

#include <arpa/inet.h>
#include <dirent.h>
#include <dlfcn.h>
#include <elf.h>
#include <errno.h>
#include <fcntl.h>
#include <link.h>
#include <linux/futex.h>
#include <netdb.h>
#include <poll.h>
#include <pthread.h>
#include <semaphore.h>
#include <signal.h>
#include <spawn.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/epoll.h>
#include <sys/file.h>
#include <sys/mman.h>
#include <sys/select.h>
#include <sys/sendfile.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/statfs.h>
#include <sys/statvfs.h>
#include <sys/syscall.h>
#include <sys/uio.h>
#include <sys/un.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>
#include <unwind.h>

#define EXPORT __attribute__((visibility("default")))
#define SCAN_WORDS 16384
#define SCAN_FRAMES 64

#if defined(__x86_64__)
#define COND_VERSION "GLIBC_2.3.2"
#else
#define COND_VERSION "GLIBC_2.17"
#endif

extern void *__libc_stack_end;

static long raw(long number, long a, long b, long c, long d) {
#if defined(__x86_64__)
  register long r10 __asm__("r10") = d;
  long result;
  __asm__ volatile("syscall" : "=a"(result) : "a"(number), "D"(a), "S"(b), "d"(c), "r"(r10) : "rcx", "r11", "memory");
  return result;
#elif defined(__aarch64__)
  register long x8 __asm__("x8") = number;
  register long x0 __asm__("x0") = a;
  register long x1 __asm__("x1") = b;
  register long x2 __asm__("x2") = c;
  register long x3 __asm__("x3") = d;
  __asm__ volatile("svc 0" : "+r"(x0) : "r"(x8), "r"(x1), "r"(x2), "r"(x3) : "memory");
  return x0;
#endif
}

static uint64_t this_thread(void) { return (uint64_t)raw(SYS_gettid, 0, 0, 0, 0); }

static uint64_t this_process(void) { return (uint64_t)raw(SYS_getpid, 0, 0, 0, 0); }

static struct tripwire_table *map_table(const char *path, size_t bytes) {
  long fd = raw(SYS_openat, AT_FDCWD, (long)path, O_RDWR | O_CREAT | O_EXCL | O_CLOEXEC, 0600);
  if (fd < 0) return NULL;
  void *mapped = MAP_FAILED;
  if (raw(SYS_ftruncate, fd, (long)bytes, 0, 0) == 0) mapped = mmap(NULL, bytes, PROT_READ | PROT_WRITE, MAP_SHARED, (int)fd, 0);
  raw(SYS_close, fd, 0, 0, 0);
  return mapped == MAP_FAILED ? NULL : mapped;
}

struct module_walk {
  struct tripwire_module *into;
  uint32_t count;
  uint32_t room;
};

static void read_build_id(const struct dl_phdr_info *info, struct tripwire_module *module) {
  for (int index = 0; index < info->dlpi_phnum; index += 1) {
    const ElfW(Phdr) *header = &info->dlpi_phdr[index];
    if (header->p_type != PT_NOTE) continue;
    const char *at = (const char *)(info->dlpi_addr + header->p_vaddr);
    const char *end = at + header->p_memsz;
    while (at + sizeof(ElfW(Nhdr)) <= end) {
      const ElfW(Nhdr) *note = (const ElfW(Nhdr) *)at;
      const char *name = at + sizeof *note;
      const char *body = name + ((note->n_namesz + 3) & ~3u);
      if (note->n_type == NT_GNU_BUILD_ID && note->n_namesz == 4 && !memcmp(name, "GNU", 4)) {
        module->id_length = note->n_descsz < TRIPWIRE_ID_BYTES ? note->n_descsz : TRIPWIRE_ID_BYTES;
        memcpy(module->id, body, module->id_length);
        return;
      }
      at = body + ((note->n_descsz + 3) & ~3u);
    }
  }
}

static int add_module(struct dl_phdr_info *info, size_t size, void *context) {
  (void)size;
  struct module_walk *walk = context;
  uint64_t start = UINT64_MAX, end = 0;
  for (int index = 0; index < info->dlpi_phnum; index += 1) {
    const ElfW(Phdr) *header = &info->dlpi_phdr[index];
    if (header->p_type != PT_LOAD || !(header->p_flags & PF_X)) continue;
    uint64_t from = info->dlpi_addr + header->p_vaddr;
    if (from < start) start = from;
    if (from + header->p_memsz > end) end = from + header->p_memsz;
  }
  if (!end) return 0;
  for (uint32_t index = 0; index < walk->count; index += 1) {
    if (walk->into[index].start == start && walk->into[index].end == end) return 0;
  }
  if (walk->count >= walk->room) return 1;
  struct tripwire_module *module = &walk->into[walk->count];
  module->start = start;
  module->end = end;
  module->bias = info->dlpi_addr;
  const char *path = info->dlpi_name && *info->dlpi_name ? info->dlpi_name : NULL;
  if (path) {
    size_t length = strnlen(path, sizeof module->path - 1);
    memcpy(module->path, path, length);
    module->path[length] = 0;
  } else {
    long length = raw(SYS_readlinkat, AT_FDCWD, (long)"/proc/self/exe", (long)module->path, sizeof module->path - 1);
    module->path[length > 0 ? length : 0] = 0;
  }
  read_build_id(info, module);
  walk->count += 1;
  return 0;
}

static uint32_t list_modules(struct tripwire_module *into, uint32_t known, uint32_t room) {
  struct module_walk walk = {into, known, room};
  dl_iterate_phdr(add_module, &walk);
  return walk.count;
}

struct stack_walk {
  uintptr_t *into;
  uint32_t count;
  uint32_t room;
  uint32_t skip;
  uintptr_t frame;
};

static _Unwind_Reason_Code add_frame(struct _Unwind_Context *context, void *argument) {
  struct stack_walk *walk = argument;
  uintptr_t address = _Unwind_GetIP(context);
  if (!address) return _URC_END_OF_STACK;
  walk->frame = _Unwind_GetCFA(context);
  if (walk->skip) {
    walk->skip -= 1;
    return _URC_NO_REASON;
  }
  if (walk->count >= walk->room) return _URC_END_OF_STACK;
  walk->into[walk->count] = address;
  walk->count += 1;
  return _URC_NO_REASON;
}

struct code_range {
  uintptr_t start;
  uintptr_t end;
};

static struct code_range code_ranges[TRIPWIRE_MAX_MODULES];
static uint32_t code_range_count;

static int add_code_range(struct dl_phdr_info *info, size_t size, void *context) {
  (void)size;
  (void)context;
  for (int index = 0; index < info->dlpi_phnum && code_range_count < TRIPWIRE_MAX_MODULES; index += 1) {
    const ElfW(Phdr) *header = &info->dlpi_phdr[index];
    if (header->p_type != PT_LOAD || !(header->p_flags & PF_X)) continue;
    code_ranges[code_range_count].start = info->dlpi_addr + header->p_vaddr;
    code_ranges[code_range_count].end = info->dlpi_addr + header->p_vaddr + header->p_memsz;
    code_range_count += 1;
  }
  return 0;
}

static int follows_call(uintptr_t address) {
#if defined(__x86_64__)
  for (uint32_t index = 0; index < code_range_count; index += 1) {
    if (address < code_ranges[index].start + 8 || address >= code_ranges[index].end) continue;
    const uint8_t *at = (const uint8_t *)address;
    if (at[-5] == 0xe8) return 1;
    for (int length = 2; length <= 7; length += 1) {
      if (at[-length] == 0xff && (at[-length + 1] & 0x38) == 0x10) return 1;
    }
    return 0;
  }
#else
  (void)address;
#endif
  return 0;
}

static uint32_t backtrace_here(uintptr_t *into, uint32_t room, uint32_t *unwound) {
  struct stack_walk walk = {into, 0, room, 2, 0};
  _Unwind_Backtrace(add_frame, &walk);
  *unwound = walk.count;
  uintptr_t top = (uintptr_t)__libc_stack_end;
  if (this_thread() != this_process() || walk.frame >= top || top - walk.frame > (64u << 20)) return walk.count;
  if (!code_range_count) dl_iterate_phdr(add_code_range, NULL);
  uint32_t found = 0;
  const uintptr_t *word = (const uintptr_t *)(walk.frame & ~(uintptr_t)7);
  for (uint32_t index = 0; index < SCAN_WORDS && (uintptr_t)(word + index) < top; index += 1) {
    if (walk.count >= room || found >= SCAN_FRAMES) break;
    if (!follows_call(word[index])) continue;
    into[walk.count] = word[index];
    walk.count += 1;
    found += 1;
  }
  return walk.count;
}

static const struct tripwire_platform linux_calls = {
  .thread = this_thread,
  .process = this_process,
  .modules = list_modules,
  .backtrace = backtrace_here,
  .map = map_table,
};

static int child_program(void) {
  static char line[65536];
  long fd = raw(SYS_openat, AT_FDCWD, (long)"/proc/self/cmdline", O_RDONLY | O_CLOEXEC, 0);
  if (fd < 0) return 0;
  long length = raw(SYS_read, fd, (long)line, sizeof line - 1, 0);
  raw(SYS_close, fd, 0, 0, 0);
  for (long at = 0; at < length; at += (long)strnlen(line + at, (size_t)(length - at)) + 1) {
    if (!strncmp(line + at, "--type=", 7)) return 1;
  }
  return 0;
}

__attribute__((constructor)) static void start(void) {
  const char *folder = getenv("ARDIA_TRIPWIRE_DIR");
  const char *threads = getenv("ARDIA_TRIPWIRE_THREADS");
  const char *only = getenv("ARDIA_TRIPWIRE_PROGRAM");
  char program[TRIPWIRE_PATH_BYTES];
  if (!folder || !*folder || child_program()) return;
  long length = raw(SYS_readlinkat, AT_FDCWD, (long)"/proc/self/exe", (long)program, sizeof program - 1);
  if (length <= 0) return;
  program[length] = 0;
  const char *name = strrchr(program, '/');
  if (only && *only && strcmp(name ? name + 1 : program, only)) return;
  tripwire_start(&linux_calls, folder, program, threads && !strcmp(threads, "all"));
}

static void *find(const char *name) {
  void *found = NULL;
  if (!strncmp(name, "pthread_cond_", 13) && strcmp(name, "pthread_cond_clockwait")) found = dlvsym(RTLD_NEXT, name, COND_VERSION);
  if (!found) found = dlsym(RTLD_NEXT, name);
  if (!found) {
    static const char lost[] = "tripwire: this C library lacks a function the program calls\n";
    raw(SYS_write, 2, (long)lost, sizeof lost - 1, 0);
    abort();
  }
  return found;
}

static void note(enum tripwire_kind kind, const char *call, const char *target) {
  int saved = errno;
  tripwire_note(kind, call, target);
  errno = saved;
}

static void describe_socket(int fd, char *into, size_t room) {
  union {
    struct sockaddr any;
    struct sockaddr_un local;
    struct sockaddr_in inet;
    struct sockaddr_in6 inet6;
    char bytes[256];
  } peer;
  socklen_t length = sizeof peer;
  memset(&peer, 0, sizeof peer);
  if (raw(SYS_getpeername, fd, (long)&peer, (long)&length, 0) < 0) {
    snprintf(into, room, "socket:unconnected");
  } else if (peer.any.sa_family == AF_UNIX) {
    const char *path = peer.local.sun_path;
    if (length <= sizeof(sa_family_t)) snprintf(into, room, "socket:pair");
    else snprintf(into, room, "socket:%s%.100s", *path ? "" : "@", *path ? path : path + 1);
  } else if (peer.any.sa_family == AF_INET || peer.any.sa_family == AF_INET6) {
    snprintf(into, room, "socket:inet");
  } else {
    snprintf(into, room, "socket:family-%d", peer.any.sa_family);
  }
}

static void describe(int fd, char *into, size_t room) {
  char link[40];
  snprintf(link, sizeof link, "/proc/self/fd/%d", fd);
  long length = raw(SYS_readlinkat, AT_FDCWD, (long)link, (long)into, (long)room - 1);
  into[length > 0 ? length : 0] = 0;
  if (!strncmp(into, "socket:", 7)) describe_socket(fd, into, room);
}

static void note_fd(const char *call, int fd, int dont_wait) {
  struct stat info;
  char target[TRIPWIRE_TARGET_BYTES];
  if (fd < 0 || fd == STDOUT_FILENO || fd == STDERR_FILENO) return;
  if (raw(SYS_fstat, fd, (long)&info, 0, 0) < 0) return;
  int regular = S_ISREG(info.st_mode) || S_ISDIR(info.st_mode) || S_ISBLK(info.st_mode);
  if (!regular && !S_ISSOCK(info.st_mode) && !S_ISFIFO(info.st_mode)) return;
  if (!regular && (dont_wait || (raw(SYS_fcntl, fd, F_GETFL, 0, 0) & O_NONBLOCK))) return;
  describe(fd, target, sizeof target);
  note(regular ? TRIPWIRE_FILE : S_ISSOCK(info.st_mode) ? TRIPWIRE_SOCKET : TRIPWIRE_PIPE, call, target);
}

static void note_flush(const char *call, int fd) {
  char target[TRIPWIRE_TARGET_BYTES];
  describe(fd, target, sizeof target);
  note(TRIPWIRE_FLUSH, call, target);
}

static void note_at(const char *call, int folder, const char *path) {
  char target[TRIPWIRE_TARGET_BYTES];
  if (!path || !*path) {
    note_fd(call, folder, 0);
    return;
  }
  if (*path == '/' || folder == AT_FDCWD) {
    note(TRIPWIRE_FILE, call, path);
    return;
  }
  describe(folder, target, sizeof target);
  size_t used = strnlen(target, sizeof target - 1);
  snprintf(target + used, sizeof target - used, "/%s", path);
  note(TRIPWIRE_FILE, call, target);
}

static void note_poll(const char *call, const struct pollfd *polled, nfds_t count) {
  char target[TRIPWIRE_TARGET_BYTES] = "";
  char one[TRIPWIRE_TARGET_BYTES];
  size_t used = 0;
  for (nfds_t index = 0; index < count && used + 1 < sizeof target; index += 1) {
    if (polled[index].fd < 0) continue;
    describe(polled[index].fd, one, sizeof one);
    int wrote = snprintf(target + used, sizeof target - used, "%s%s", used ? " " : "", one);
    if (wrote < 0) break;
    used += (size_t)wrote;
  }
  note(TRIPWIRE_POLL, call, count ? target : "timer");
}

#define HOOK(type, name, parameters, arguments, record) \
  EXPORT type name parameters { \
    static type(*real) parameters; \
    if (!real) real = (type(*) parameters)find(#name); \
    if (tripwire_watching()) { \
      record; \
    } \
    return real arguments; \
  }

#define PATH_HOOK(type, name, parameters, arguments, path) HOOK(type, name, parameters, arguments, note(TRIPWIRE_FILE, #name, path))
#define AT_HOOK(type, name, parameters, arguments, folder, path) HOOK(type, name, parameters, arguments, note_at(#name, folder, path))
#define FD_HOOK(type, name, parameters, arguments, fd) HOOK(type, name, parameters, arguments, note_fd(#name, fd, 0))

#define OPEN_MODE \
  mode_t mode = 0; \
  if (flags & (O_CREAT | O_TMPFILE)) { \
    va_list rest; \
    va_start(rest, flags); \
    mode = va_arg(rest, mode_t); \
    va_end(rest); \
  }

#define OPEN(name) \
  EXPORT int name(const char *path, int flags, ...) { \
    static int (*real)(const char *, int, ...); \
    OPEN_MODE \
    if (!real) real = (int (*)(const char *, int, ...))find(#name); \
    if (tripwire_watching()) note(TRIPWIRE_FILE, #name, path); \
    return real(path, flags, mode); \
  }

#define OPENAT(name) \
  EXPORT int name(int folder, const char *path, int flags, ...) { \
    static int (*real)(int, const char *, int, ...); \
    OPEN_MODE \
    if (!real) real = (int (*)(int, const char *, int, ...))find(#name); \
    if (tripwire_watching()) note_at(#name, folder, path); \
    return real(folder, path, flags, mode); \
  }

OPEN(open)
OPEN(open64)
OPENAT(openat)
OPENAT(openat64)

int __open_2(const char *path, int flags);
int __open64_2(const char *path, int flags);
ssize_t __read_chk(int fd, void *into, size_t bytes, size_t room);
ssize_t __pread_chk(int fd, void *into, size_t bytes, off_t at, size_t room);
ssize_t __pread64_chk(int fd, void *into, size_t bytes, off64_t at, size_t room);
ssize_t __recv_chk(int fd, void *into, size_t bytes, size_t room, int flags);
int __poll_chk(struct pollfd *polled, nfds_t count, int timeout, size_t room);
char *__realpath_chk(const char *path, char *into, size_t room);
ssize_t __readlink_chk(const char *path, char *into, size_t bytes, size_t room);

PATH_HOOK(int, __open_2, (const char *path, int flags), (path, flags), path)
PATH_HOOK(int, __open64_2, (const char *path, int flags), (path, flags), path)
PATH_HOOK(int, creat, (const char *path, mode_t mode), (path, mode), path)
PATH_HOOK(FILE *, fopen, (const char *path, const char *mode), (path, mode), path)
PATH_HOOK(FILE *, fopen64, (const char *path, const char *mode), (path, mode), path)
PATH_HOOK(DIR *, opendir, (const char *path), (path), path)
PATH_HOOK(int, stat, (const char *path, struct stat *into), (path, into), path)
PATH_HOOK(int, stat64, (const char *path, struct stat64 *into), (path, into), path)
PATH_HOOK(int, lstat, (const char *path, struct stat *into), (path, into), path)
PATH_HOOK(int, lstat64, (const char *path, struct stat64 *into), (path, into), path)
AT_HOOK(int, fstatat, (int folder, const char *path, struct stat *into, int flags), (folder, path, into, flags), folder, path)
AT_HOOK(int, fstatat64, (int folder, const char *path, struct stat64 *into, int flags), (folder, path, into, flags), folder, path)
AT_HOOK(int, statx, (int folder, const char *restrict path, int flags, unsigned mask, struct statx *restrict into), (folder, path, flags, mask, into), folder, path)
PATH_HOOK(int, access, (const char *path, int mode), (path, mode), path)
AT_HOOK(int, faccessat, (int folder, const char *path, int mode, int flags), (folder, path, mode, flags), folder, path)
PATH_HOOK(int, statfs, (const char *path, struct statfs *into), (path, into), path)
PATH_HOOK(int, statfs64, (const char *path, struct statfs64 *into), (path, into), path)
PATH_HOOK(int, statvfs, (const char *path, struct statvfs *into), (path, into), path)
PATH_HOOK(int, statvfs64, (const char *path, struct statvfs64 *into), (path, into), path)
PATH_HOOK(ssize_t, readlink, (const char *path, char *into, size_t bytes), (path, into, bytes), path)
PATH_HOOK(ssize_t, __readlink_chk, (const char *path, char *into, size_t bytes, size_t room), (path, into, bytes, room), path)
AT_HOOK(ssize_t, readlinkat, (int folder, const char *path, char *into, size_t bytes), (folder, path, into, bytes), folder, path)
PATH_HOOK(char *, realpath, (const char *path, char *into), (path, into), path)
PATH_HOOK(char *, __realpath_chk, (const char *path, char *into, size_t room), (path, into, room), path)
PATH_HOOK(int, unlink, (const char *path), (path), path)
AT_HOOK(int, unlinkat, (int folder, const char *path, int flags), (folder, path, flags), folder, path)
PATH_HOOK(int, remove, (const char *path), (path), path)
PATH_HOOK(int, rmdir, (const char *path), (path), path)
PATH_HOOK(int, mkdir, (const char *path, mode_t mode), (path, mode), path)
AT_HOOK(int, mkdirat, (int folder, const char *path, mode_t mode), (folder, path, mode), folder, path)
PATH_HOOK(int, rename, (const char *from, const char *to), (from, to), to)
AT_HOOK(int, renameat, (int from_folder, const char *from, int folder, const char *to), (from_folder, from, folder, to), folder, to)
AT_HOOK(int, renameat2, (int from_folder, const char *from, int folder, const char *to, unsigned flags), (from_folder, from, folder, to, flags), folder, to)
PATH_HOOK(int, link, (const char *from, const char *to), (from, to), to)
PATH_HOOK(int, symlink, (const char *from, const char *to), (from, to), to)
PATH_HOOK(int, chmod, (const char *path, mode_t mode), (path, mode), path)
PATH_HOOK(int, truncate, (const char *path, off_t length), (path, length), path)
PATH_HOOK(int, mkstemp, (char *path), (path), path)
PATH_HOOK(int, mkostemp, (char *path, int flags), (path, flags), path)
PATH_HOOK(char *, mkdtemp, (char *path), (path), path)
FD_HOOK(int, ftruncate, (int fd, off_t length), (fd, length), fd)
FD_HOOK(int, ftruncate64, (int fd, off64_t length), (fd, length), fd)
FD_HOOK(int, fallocate, (int fd, int mode, off_t at, off_t length), (fd, mode, at, length), fd)
FD_HOOK(int, posix_fallocate, (int fd, off_t at, off_t length), (fd, at, length), fd)
FD_HOOK(int, posix_fallocate64, (int fd, off64_t at, off64_t length), (fd, at, length), fd)
FD_HOOK(ssize_t, read, (int fd, void *into, size_t bytes), (fd, into, bytes), fd)
FD_HOOK(ssize_t, __read_chk, (int fd, void *into, size_t bytes, size_t room), (fd, into, bytes, room), fd)
FD_HOOK(ssize_t, pread, (int fd, void *into, size_t bytes, off_t at), (fd, into, bytes, at), fd)
FD_HOOK(ssize_t, pread64, (int fd, void *into, size_t bytes, off64_t at), (fd, into, bytes, at), fd)
FD_HOOK(ssize_t, __pread_chk, (int fd, void *into, size_t bytes, off_t at, size_t room), (fd, into, bytes, at, room), fd)
FD_HOOK(ssize_t, __pread64_chk, (int fd, void *into, size_t bytes, off64_t at, size_t room), (fd, into, bytes, at, room), fd)
FD_HOOK(ssize_t, readv, (int fd, const struct iovec *parts, int count), (fd, parts, count), fd)
FD_HOOK(ssize_t, write, (int fd, const void *from, size_t bytes), (fd, from, bytes), fd)
FD_HOOK(ssize_t, pwrite, (int fd, const void *from, size_t bytes, off_t at), (fd, from, bytes, at), fd)
FD_HOOK(ssize_t, pwrite64, (int fd, const void *from, size_t bytes, off64_t at), (fd, from, bytes, at), fd)
FD_HOOK(ssize_t, writev, (int fd, const struct iovec *parts, int count), (fd, parts, count), fd)
FD_HOOK(ssize_t, copy_file_range, (int from, off64_t *from_at, int to, off64_t *to_at, size_t bytes, unsigned flags), (from, from_at, to, to_at, bytes, flags), from)
FD_HOOK(ssize_t, sendfile, (int to, int from, off_t *at, size_t bytes), (to, from, at, bytes), from)
FD_HOOK(ssize_t, sendfile64, (int to, int from, off64_t *at, size_t bytes), (to, from, at, bytes), from)
HOOK(int, flock, (int fd, int operation), (fd, operation), if (!(operation & (LOCK_NB | LOCK_UN))) note_fd("flock", fd, 0))
HOOK(int, fsync, (int fd), (fd), note_flush("fsync", fd))
HOOK(int, fdatasync, (int fd), (fd), note_flush("fdatasync", fd))
HOOK(int, syncfs, (int fd), (fd), note_flush("syncfs", fd))
HOOK(int, msync, (void *at, size_t bytes, int flags), (at, bytes, flags), if (flags & MS_SYNC) note(TRIPWIRE_FLUSH, "msync", ""))

EXPORT void sync(void) {
  static void (*real)(void);
  if (!real) real = (void (*)(void))find("sync");
  if (tripwire_watching()) note(TRIPWIRE_FLUSH, "sync", "");
  real();
}

EXPORT int connect(int fd, const struct sockaddr *to, socklen_t length) {
  static int (*real)(int, const struct sockaddr *, socklen_t);
  if (!real) real = (int (*)(int, const struct sockaddr *, socklen_t))find("connect");
  if (tripwire_watching() && to && !(raw(SYS_fcntl, fd, F_GETFL, 0, 0) & O_NONBLOCK)) {
    char target[TRIPWIRE_TARGET_BYTES] = "socket:inet";
    if (to->sa_family == AF_UNIX) {
      const char *path = ((const struct sockaddr_un *)to)->sun_path;
      snprintf(target, sizeof target, "socket:%s%.100s", *path ? "" : "@", *path ? path : path + 1);
    }
    note(TRIPWIRE_SOCKET, "connect", target);
  }
  return real(fd, to, length);
}

HOOK(ssize_t, recv, (int fd, void *into, size_t bytes, int flags), (fd, into, bytes, flags), note_fd("recv", fd, flags & MSG_DONTWAIT))
HOOK(ssize_t, __recv_chk, (int fd, void *into, size_t bytes, size_t room, int flags), (fd, into, bytes, room, flags), note_fd("recv", fd, flags & MSG_DONTWAIT))
HOOK(ssize_t, recvfrom, (int fd, void *restrict into, size_t bytes, int flags, struct sockaddr *restrict from, socklen_t *restrict length), (fd, into, bytes, flags, from, length), note_fd("recvfrom", fd, flags & MSG_DONTWAIT))
HOOK(ssize_t, recvmsg, (int fd, struct msghdr *message, int flags), (fd, message, flags), note_fd("recvmsg", fd, flags & MSG_DONTWAIT))
HOOK(ssize_t, send, (int fd, const void *from, size_t bytes, int flags), (fd, from, bytes, flags), note_fd("send", fd, flags & MSG_DONTWAIT))
HOOK(ssize_t, sendto, (int fd, const void *from, size_t bytes, int flags, const struct sockaddr *to, socklen_t length), (fd, from, bytes, flags, to, length), note_fd("sendto", fd, flags & MSG_DONTWAIT))
HOOK(ssize_t, sendmsg, (int fd, const struct msghdr *message, int flags), (fd, message, flags), note_fd("sendmsg", fd, flags & MSG_DONTWAIT))
FD_HOOK(int, accept, (int fd, struct sockaddr *restrict from, socklen_t *restrict length), (fd, from, length), fd)
FD_HOOK(int, accept4, (int fd, struct sockaddr *restrict from, socklen_t *restrict length, int flags), (fd, from, length, flags), fd)
HOOK(int, getaddrinfo, (const char *restrict host, const char *restrict service, const struct addrinfo *restrict hints, struct addrinfo **restrict found), (host, service, hints, found), note(TRIPWIRE_DNS, "getaddrinfo", ""))

HOOK(int, poll, (struct pollfd *polled, nfds_t count, int timeout), (polled, count, timeout), if (timeout) note_poll("poll", polled, count))
HOOK(int, __poll_chk, (struct pollfd *polled, nfds_t count, int timeout, size_t room), (polled, count, timeout, room), if (timeout) note_poll("poll", polled, count))
HOOK(int, ppoll, (struct pollfd *polled, nfds_t count, const struct timespec *timeout, const sigset_t *mask), (polled, count, timeout, mask), if (!timeout || timeout->tv_sec || timeout->tv_nsec) note_poll("ppoll", polled, count))
HOOK(int, select, (int count, fd_set *restrict readable, fd_set *restrict writable, fd_set *restrict failed, struct timeval *restrict timeout), (count, readable, writable, failed, timeout), if (!timeout || timeout->tv_sec || timeout->tv_usec) note(TRIPWIRE_POLL, "select", ""))
HOOK(int, epoll_wait, (int fd, struct epoll_event *events, int count, int timeout), (fd, events, count, timeout), if (timeout) note(TRIPWIRE_POLL, "epoll_wait", "epoll"))
HOOK(int, epoll_pwait, (int fd, struct epoll_event *events, int count, int timeout, const sigset_t *mask), (fd, events, count, timeout, mask), if (timeout) note(TRIPWIRE_POLL, "epoll_pwait", "epoll"))
HOOK(int, epoll_pwait2, (int fd, struct epoll_event *events, int count, const struct timespec *timeout, const sigset_t *mask), (fd, events, count, timeout, mask), if (!timeout || timeout->tv_sec || timeout->tv_nsec) note(TRIPWIRE_POLL, "epoll_pwait2", "epoll"))

HOOK(int, pthread_cond_wait, (pthread_cond_t *restrict condition, pthread_mutex_t *restrict mutex), (condition, mutex), note(TRIPWIRE_CONDITION, "pthread_cond_wait", ""))
HOOK(int, pthread_cond_timedwait, (pthread_cond_t *restrict condition, pthread_mutex_t *restrict mutex, const struct timespec *restrict until), (condition, mutex, until), note(TRIPWIRE_CONDITION, "pthread_cond_timedwait", ""))
HOOK(int, pthread_cond_clockwait, (pthread_cond_t *restrict condition, pthread_mutex_t *restrict mutex, clockid_t clock, const struct timespec *restrict until), (condition, mutex, clock, until), note(TRIPWIRE_CONDITION, "pthread_cond_clockwait", ""))
HOOK(int, pthread_join, (pthread_t thread, void **result), (thread, result), note(TRIPWIRE_JOIN, "pthread_join", ""))
HOOK(int, sem_wait, (sem_t *semaphore), (semaphore), note(TRIPWIRE_SEMAPHORE, "sem_wait", ""))
HOOK(int, sem_timedwait, (sem_t *restrict semaphore, const struct timespec *restrict until), (semaphore, until), note(TRIPWIRE_SEMAPHORE, "sem_timedwait", ""))

EXPORT int pthread_mutex_lock(pthread_mutex_t *mutex) {
  static int (*real)(pthread_mutex_t *);
  static int (*attempt)(pthread_mutex_t *);
  if (!real) real = (int (*)(pthread_mutex_t *))find("pthread_mutex_lock");
  if (!tripwire_watching()) return real(mutex);
  if (!attempt) attempt = (int (*)(pthread_mutex_t *))find("pthread_mutex_trylock");
  int result = attempt(mutex);
  if (result != EBUSY) return result;
  note(TRIPWIRE_LOCK, "pthread_mutex_lock", "contended");
  return real(mutex);
}

HOOK(int, nanosleep, (const struct timespec *wanted, struct timespec *left), (wanted, left), note(TRIPWIRE_SLEEP, "nanosleep", ""))
HOOK(int, clock_nanosleep, (clockid_t clock, int flags, const struct timespec *wanted, struct timespec *left), (clock, flags, wanted, left), note(TRIPWIRE_SLEEP, "clock_nanosleep", ""))
HOOK(int, usleep, (useconds_t wanted), (wanted), note(TRIPWIRE_SLEEP, "usleep", ""))
HOOK(unsigned, sleep, (unsigned wanted), (wanted), note(TRIPWIRE_SLEEP, "sleep", ""))

HOOK(pid_t, fork, (void), (), note(TRIPWIRE_PROCESS, "fork", ""))
HOOK(int, posix_spawn, (pid_t *restrict child, const char *restrict path, const posix_spawn_file_actions_t *actions, const posix_spawnattr_t *restrict attributes, char *const arguments[restrict], char *const environment[restrict]), (child, path, actions, attributes, arguments, environment), note(TRIPWIRE_PROCESS, "posix_spawn", path))
HOOK(int, posix_spawnp, (pid_t *restrict child, const char *restrict path, const posix_spawn_file_actions_t *actions, const posix_spawnattr_t *restrict attributes, char *const arguments[restrict], char *const environment[restrict]), (child, path, actions, attributes, arguments, environment), note(TRIPWIRE_PROCESS, "posix_spawnp", path))
HOOK(int, system, (const char *command), (command), note(TRIPWIRE_PROCESS, "system", command))
HOOK(FILE *, popen, (const char *command, const char *mode), (command, mode), note(TRIPWIRE_PROCESS, "popen", command))
HOOK(pid_t, waitpid, (pid_t child, int *status, int flags), (child, status, flags), if (!(flags & WNOHANG)) note(TRIPWIRE_PROCESS, "waitpid", ""))
HOOK(int, waitid, (idtype_t type, id_t id, siginfo_t *into, int flags), (type, id, into, flags), if (!(flags & WNOHANG)) note(TRIPWIRE_PROCESS, "waitid", ""))

HOOK(void *, dlopen, (const char *path, int flags), (path, flags), if (path && !(flags & RTLD_NOLOAD)) note(TRIPWIRE_LIBRARY, "dlopen", path))

static void note_syscall(long number, const long *a) {
  int operation;
  switch (number) {
    case SYS_futex:
      operation = (int)a[1] & FUTEX_CMD_MASK;
      if (operation == FUTEX_WAIT || operation == FUTEX_WAIT_BITSET || operation == FUTEX_LOCK_PI) note(TRIPWIRE_LOCK, "futex", a[3] ? "with a limit" : "");
      return;
    case SYS_openat:
    case SYS_openat2:
    case SYS_statx:
    case SYS_newfstatat:
    case SYS_unlinkat:
    case SYS_faccessat2:
      note_at("syscall", (int)a[0], (const char *)a[1]);
      return;
    case SYS_renameat2:
      note_at("syscall", (int)a[2], (const char *)a[3]);
      return;
    case SYS_fsync:
    case SYS_fdatasync:
      note_flush("syscall", (int)a[0]);
      return;
    case SYS_copy_file_range:
      note_fd("syscall", (int)a[0], 0);
      return;
    default:
      return;
  }
}

EXPORT long syscall(long number, ...) {
  static long (*real)(long, ...);
  long a[6];
  va_list rest;
  va_start(rest, number);
  for (int index = 0; index < 6; index += 1) a[index] = va_arg(rest, long);
  va_end(rest);
  if (!real) real = (long (*)(long, ...))find("syscall");
  if (tripwire_watching()) note_syscall(number, a);
  return real(number, a[0], a[1], a[2], a[3], a[4], a[5]);
}
