#define _GNU_SOURCE
#include <dlfcn.h>
#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/syscall.h>
#include <time.h>
#include <unistd.h>
static void note(const char *what, void *from) {
  if (syscall(SYS_gettid) != getpid()) return;
  Dl_info info;
  const char *name = dladdr(from, &info) && info.dli_fname ? strrchr(info.dli_fname, '/') : 0;
  struct timespec now;
  clock_gettime(CLOCK_REALTIME, &now);
  char line[256];
  int n = snprintf(line, sizeof line, "ardia-shim %d %ld.%06ld %s %s+%lx\n", getpid(), now.tv_sec, now.tv_nsec / 1000, what, name ? name + 1 : "?", (unsigned long)((char *)from - (char *)info.dli_fbase));
  write(2, line, n);
}
int pthread_join(pthread_t thread, void **result) {
  static int (*real)(pthread_t, void **);
  if (!real) real = dlsym(RTLD_NEXT, "pthread_join");
  note("join", __builtin_return_address(0));
  return real(thread, result);
}
int fsync(int fd) {
  static int (*real)(int);
  if (!real) real = dlsym(RTLD_NEXT, "fsync");
  note("fsync", __builtin_return_address(0));
  return real(fd);
}
int fdatasync(int fd) {
  static int (*real)(int);
  if (!real) real = dlsym(RTLD_NEXT, "fdatasync");
  note("fdatasync", __builtin_return_address(0));
  return real(fd);
}
