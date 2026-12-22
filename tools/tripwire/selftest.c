#define _GNU_SOURCE
#include <dlfcn.h>
#include <fcntl.h>
#include <poll.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/un.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#ifdef __APPLE__
#include <dispatch/dispatch.h>
#else
#include <linux/futex.h>
#include <semaphore.h>
#include <sys/syscall.h>
#endif

#define NAMED __attribute__((noinline))

static pthread_mutex_t mutex = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t condition = PTHREAD_COND_INITIALIZER;
static int ready;
static atomic_int worked;

static void *answer(void *unused) {
  (void)unused;
  pthread_mutex_lock(&mutex);
  ready = 1;
  pthread_cond_signal(&condition);
  pthread_mutex_unlock(&mutex);
  return NULL;
}

static void *read_elsewhere(void *path) {
  close(open(path, O_RDONLY));
  atomic_store(&worked, 1);
  return NULL;
}

NAMED void wait_for_a_file(const char *path) {
  int fd = open(path, O_RDWR | O_CREAT, 0600);
  if (write(fd, "x", 1) != 1) abort();
  fsync(fd);
  close(fd);
}

NAMED void wait_for_a_condition(void) {
  pthread_t thread;
  pthread_mutex_lock(&mutex);
  pthread_create(&thread, NULL, answer, NULL);
  while (!ready) pthread_cond_wait(&condition, &mutex);
  pthread_mutex_unlock(&mutex);
  pthread_join(thread, NULL);
}

NAMED void wait_for_a_socket(void) {
  int pair[2];
  char byte;
  if (socketpair(AF_UNIX, SOCK_STREAM, 0, pair)) abort();
  if (send(pair[0], "x", 1, MSG_DONTWAIT) != 1) abort();
  if (recv(pair[1], &byte, 1, 0) != 1) abort();
  struct pollfd idle = {.fd = pair[1], .events = POLLIN};
  poll(&idle, 1, 0);
  poll(&idle, 1, 1);
  close(pair[0]);
  close(pair[1]);
}

#ifdef __APPLE__
NAMED void wait_for_a_semaphore(void) {
  dispatch_semaphore_t semaphore = dispatch_semaphore_create(0);
  dispatch_semaphore_signal(semaphore);
  dispatch_semaphore_wait(semaphore, DISPATCH_TIME_FOREVER);
  dispatch_release(semaphore);
}
#else
NAMED void wait_for_a_lock(void) {
  uint32_t value = 0;
  struct timespec limit = {.tv_nsec = 1000};
  syscall(SYS_futex, &value, FUTEX_WAIT | FUTEX_PRIVATE_FLAG, 0, &limit, NULL, 0);
}

NAMED void wait_for_a_semaphore(void) {
  sem_t semaphore;
  sem_init(&semaphore, 0, 1);
  sem_wait(&semaphore);
  sem_destroy(&semaphore);
}
#endif

NAMED void wait_for_a_program(void) {
  pid_t child = fork();
  if (child == 0) _exit(0);
  if (waitpid(child, NULL, 0) != child) abort();
}

int main(int count, char **arguments) {
  if (count != 2) return 64;
  uint64_t (*mark)(void) = (uint64_t(*)(void))dlsym(RTLD_DEFAULT, "ardia_tripwire_mark");
  if (!mark) return 65;
  pthread_t worker;
  struct stat info;
  wait_for_a_file(arguments[1]);
  uint64_t before = mark();
  pthread_create(&worker, NULL, read_elsewhere, arguments[1]);
  while (!atomic_load(&worked)) sched_yield();
  uint64_t after_worker = mark();
  wait_for_a_condition();
  wait_for_a_socket();
#ifndef __APPLE__
  wait_for_a_lock();
#endif
  wait_for_a_program();
  wait_for_a_semaphore();
  if (stat("/no/such/file", &info) == 0) return 66;
  printf("%llu %llu %llu\n", (unsigned long long)before, (unsigned long long)after_worker, (unsigned long long)mark());
  fflush(stdout);
  _exit(0);
}
