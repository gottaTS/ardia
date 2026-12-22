#include <pthread.h>
#include <stdatomic.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/syscall.h>
#include <time.h>
#include <unistd.h>
#include <vulkan/vulkan.h>
#include <vulkan/vk_layer.h>
#define EXPORT __attribute__((visibility("default")))
#define DEVICE_CALLS(X) X(DestroyDevice) X(CreateGraphicsPipelines) X(CreateShaderModule) X(QueueSubmit) X(QueuePresentKHR) X(AcquireNextImageKHR) X(DeviceWaitIdle) X(QueueWaitIdle) X(WaitForFences) X(GetFenceStatus) X(WaitSemaphores) X(WaitSemaphoresKHR) X(GetSemaphoreCounterValue) X(GetSemaphoreCounterValueKHR)
typedef struct Dev {
  void *key; VkDevice dev; atomic_int lost; pthread_mutex_t queue; PFN_vkGetDeviceProcAddr gdpa;
#define FIELD(n) PFN_vk##n n;
  DEVICE_CALLS(FIELD)
  struct Dev *next;
} Dev;
typedef struct Inst { void *key; VkInstance inst; PFN_vkGetInstanceProcAddr gipa; struct Inst *next; } Inst;
static Dev *devs; static Inst *insts; static pthread_mutex_t lists = PTHREAD_MUTEX_INITIALIZER;
static atomic_int builds, worker_building, submits, submit_losses;
static void *key(const void *handle) { return *(void *const *)handle; }
static Dev *dev_of(const void *handle) {
  pthread_mutex_lock(&lists); Dev *d = devs; while (d && d->key != key(handle)) d = d->next; pthread_mutex_unlock(&lists); return d;
}
static Inst *inst_of(const void *handle) {
  pthread_mutex_lock(&lists); Inst *i = insts; while (i && i->key != key(handle)) i = i->next; pthread_mutex_unlock(&lists); return i;
}
static int number(const char *name) { const char *v = getenv(name); return v ? atoi(v) : 0; }
static int listed(const char *name, int n) {
  const char *v = getenv(name); while (v && *v) { if (atoi(v) == n) return 1; v = strchr(v, ','); if (v) v++; } return 0;
}
static int on_main(void) { return syscall(SYS_gettid) == getpid(); }
static void lose_locked(Dev *d, const char *where, int n) {
  if (atomic_load(&d->lost)) return;
  d->DeviceWaitIdle(d->dev); atomic_store(&d->lost, 1);
  fprintf(stderr, "LOSE device lost in %s %d on the %s thread, worker builds in flight %d\n", where, n, on_main() ? "main" : "worker", atomic_load(&worker_building));
}
static void lose(Dev *d, const char *where, int n) { pthread_mutex_lock(&d->queue); lose_locked(d, where, n); pthread_mutex_unlock(&d->queue); }
#define GONE(d) if (atomic_load(&(d)->lost)) return VK_ERROR_DEVICE_LOST
static VKAPI_ATTR void VKAPI_CALL L_DestroyDevice(VkDevice dev, const VkAllocationCallbacks *a) {
  if (!dev) return;
  Dev *d = dev_of(dev); fprintf(stderr, "LOSE device destroyed, lost %d, on the %s thread\n", atomic_load(&d->lost), on_main() ? "main" : "worker");
  pthread_mutex_lock(&lists); Dev **at = &devs; while (*at != d) at = &(*at)->next; *at = d->next; pthread_mutex_unlock(&lists);
  d->DestroyDevice(dev, a);
}
static VKAPI_ATTR VkResult VKAPI_CALL L_CreateGraphicsPipelines(VkDevice dev, VkPipelineCache c, uint32_t n, const VkGraphicsPipelineCreateInfo *i, const VkAllocationCallbacks *a, VkPipeline *out) {
  Dev *d = dev_of(dev); int worker = !on_main();
  for (uint32_t k = 0; k < n; k++) out[k] = VK_NULL_HANDLE;
  GONE(d);
  int at = atomic_fetch_add(&builds, 1) + 1;
  if (worker) {
    atomic_fetch_add(&worker_building, 1);
    int ms = number("LOSE_SLOW_MS");
    if (ms) { struct timespec t = {ms / 1000, (ms % 1000) * 1000000L}; nanosleep(&t, NULL); }
  }
  if (listed("LOSE_AT", at)) lose(d, "pipeline build", at);
  VkResult r = atomic_load(&d->lost) ? VK_ERROR_DEVICE_LOST : d->CreateGraphicsPipelines(dev, c, n, i, a, out);
  if (worker) atomic_fetch_sub(&worker_building, 1);
  return r;
}
static VKAPI_ATTR VkResult VKAPI_CALL L_CreateShaderModule(VkDevice dev, const VkShaderModuleCreateInfo *i, const VkAllocationCallbacks *a, VkShaderModule *out) {
  Dev *d = dev_of(dev); *out = VK_NULL_HANDLE; GONE(d); return d->CreateShaderModule(dev, i, a, out);
}
static VKAPI_ATTR VkResult VKAPI_CALL L_QueueSubmit(VkQueue q, uint32_t n, const VkSubmitInfo *i, VkFence f) {
  Dev *d = dev_of(q); pthread_mutex_lock(&d->queue);
  int at = atomic_fetch_add(&submits, 1) + 1;
  if (listed("LOSE_AT_SUBMIT", at)) lose_locked(d, "submit", at);
  if (atomic_load(&worker_building) && !atomic_load(&d->lost) && atomic_load(&submit_losses) < number("LOSE_SUBMITS_DURING_BUILD")) {
    atomic_fetch_add(&submit_losses, 1); lose_locked(d, "submit", at);
  }
  VkResult r = atomic_load(&d->lost) ? VK_ERROR_DEVICE_LOST : d->QueueSubmit(q, n, i, f);
  pthread_mutex_unlock(&d->queue); return r;
}
static VKAPI_ATTR VkResult VKAPI_CALL L_QueuePresentKHR(VkQueue q, const VkPresentInfoKHR *i) {
  Dev *d = dev_of(q); pthread_mutex_lock(&d->queue);
  VkResult r = atomic_load(&d->lost) ? VK_ERROR_DEVICE_LOST : d->QueuePresentKHR(q, i);
  pthread_mutex_unlock(&d->queue); return r;
}
static VKAPI_ATTR VkResult VKAPI_CALL L_AcquireNextImageKHR(VkDevice dev, VkSwapchainKHR s, uint64_t t, VkSemaphore m, VkFence f, uint32_t *out) {
  Dev *d = dev_of(dev); GONE(d); return d->AcquireNextImageKHR(dev, s, t, m, f, out);
}
static VKAPI_ATTR VkResult VKAPI_CALL L_DeviceWaitIdle(VkDevice dev) { Dev *d = dev_of(dev); GONE(d); return d->DeviceWaitIdle(dev); }
static VKAPI_ATTR VkResult VKAPI_CALL L_QueueWaitIdle(VkQueue q) { Dev *d = dev_of(q); GONE(d); return d->QueueWaitIdle(q); }
static VKAPI_ATTR VkResult VKAPI_CALL L_WaitForFences(VkDevice dev, uint32_t n, const VkFence *f, VkBool32 all, uint64_t t) { Dev *d = dev_of(dev); GONE(d); return d->WaitForFences(dev, n, f, all, t); }
static VKAPI_ATTR VkResult VKAPI_CALL L_GetFenceStatus(VkDevice dev, VkFence f) { Dev *d = dev_of(dev); GONE(d); return d->GetFenceStatus(dev, f); }
static VKAPI_ATTR VkResult VKAPI_CALL L_WaitSemaphores(VkDevice dev, const VkSemaphoreWaitInfo *i, uint64_t t) { Dev *d = dev_of(dev); GONE(d); return d->WaitSemaphores(dev, i, t); }
static VKAPI_ATTR VkResult VKAPI_CALL L_WaitSemaphoresKHR(VkDevice dev, const VkSemaphoreWaitInfo *i, uint64_t t) { Dev *d = dev_of(dev); GONE(d); return d->WaitSemaphoresKHR(dev, i, t); }
static VKAPI_ATTR VkResult VKAPI_CALL L_GetSemaphoreCounterValue(VkDevice dev, VkSemaphore s, uint64_t *v) { Dev *d = dev_of(dev); GONE(d); return d->GetSemaphoreCounterValue(dev, s, v); }
static VKAPI_ATTR VkResult VKAPI_CALL L_GetSemaphoreCounterValueKHR(VkDevice dev, VkSemaphore s, uint64_t *v) { Dev *d = dev_of(dev); GONE(d); return d->GetSemaphoreCounterValueKHR(dev, s, v); }
EXPORT VKAPI_ATTR PFN_vkVoidFunction VKAPI_CALL vkGetDeviceProcAddr(VkDevice dev, const char *name) {
  if (!strcmp(name, "vkGetDeviceProcAddr")) return (PFN_vkVoidFunction)vkGetDeviceProcAddr;
  Dev *d = dev ? dev_of(dev) : NULL;
  if (!d) return NULL;
#define HOOK(n) if (!strcmp(name, "vk" #n)) return d->n ? (PFN_vkVoidFunction)L_##n : NULL;
  DEVICE_CALLS(HOOK)
  return d->gdpa(dev, name);
}
static VKAPI_ATTR VkResult VKAPI_CALL L_CreateDevice(VkPhysicalDevice phys, const VkDeviceCreateInfo *info, const VkAllocationCallbacks *a, VkDevice *out) {
  VkLayerDeviceCreateInfo *link = (VkLayerDeviceCreateInfo *)info->pNext;
  while (link && !(link->sType == VK_STRUCTURE_TYPE_LOADER_DEVICE_CREATE_INFO && link->function == VK_LAYER_LINK_INFO)) link = (VkLayerDeviceCreateInfo *)link->pNext;
  if (!link) return VK_ERROR_INITIALIZATION_FAILED;
  PFN_vkGetInstanceProcAddr gipa = link->u.pLayerInfo->pfnNextGetInstanceProcAddr;
  PFN_vkGetDeviceProcAddr gdpa = link->u.pLayerInfo->pfnNextGetDeviceProcAddr;
  link->u.pLayerInfo = link->u.pLayerInfo->pNext;
  Inst *i = inst_of(phys);
  VkResult r = ((PFN_vkCreateDevice)gipa(i ? i->inst : VK_NULL_HANDLE, "vkCreateDevice"))(phys, info, a, out);
  if (r != VK_SUCCESS) return r;
  Dev *d = calloc(1, sizeof *d); d->key = key(*out); d->dev = *out; d->gdpa = gdpa; pthread_mutex_init(&d->queue, NULL);
#define LOAD(n) d->n = (PFN_vk##n)gdpa(*out, "vk" #n);
  DEVICE_CALLS(LOAD)
  pthread_mutex_lock(&lists); d->next = devs; devs = d; pthread_mutex_unlock(&lists);
  fprintf(stderr, "LOSE device created\n"); return r;
}
static VKAPI_ATTR VkResult VKAPI_CALL L_CreateInstance(const VkInstanceCreateInfo *info, const VkAllocationCallbacks *a, VkInstance *out) {
  VkLayerInstanceCreateInfo *link = (VkLayerInstanceCreateInfo *)info->pNext;
  while (link && !(link->sType == VK_STRUCTURE_TYPE_LOADER_INSTANCE_CREATE_INFO && link->function == VK_LAYER_LINK_INFO)) link = (VkLayerInstanceCreateInfo *)link->pNext;
  if (!link) return VK_ERROR_INITIALIZATION_FAILED;
  PFN_vkGetInstanceProcAddr gipa = link->u.pLayerInfo->pfnNextGetInstanceProcAddr;
  link->u.pLayerInfo = link->u.pLayerInfo->pNext;
  VkResult r = ((PFN_vkCreateInstance)gipa(VK_NULL_HANDLE, "vkCreateInstance"))(info, a, out);
  if (r != VK_SUCCESS) return r;
  Inst *i = calloc(1, sizeof *i); i->key = key(*out); i->inst = *out; i->gipa = gipa;
  pthread_mutex_lock(&lists); i->next = insts; insts = i; pthread_mutex_unlock(&lists); return r;
}
static VKAPI_ATTR void VKAPI_CALL L_DestroyInstance(VkInstance inst, const VkAllocationCallbacks *a) {
  if (!inst) return;
  Inst *i = inst_of(inst); PFN_vkDestroyInstance down = (PFN_vkDestroyInstance)i->gipa(inst, "vkDestroyInstance");
  pthread_mutex_lock(&lists); Inst **at = &insts; while (*at != i) at = &(*at)->next; *at = i->next; pthread_mutex_unlock(&lists);
  down(inst, a); free(i);
}
EXPORT VKAPI_ATTR PFN_vkVoidFunction VKAPI_CALL vkGetInstanceProcAddr(VkInstance inst, const char *name) {
  if (!strcmp(name, "vkGetInstanceProcAddr")) return (PFN_vkVoidFunction)vkGetInstanceProcAddr;
  if (!strcmp(name, "vkCreateInstance")) return (PFN_vkVoidFunction)L_CreateInstance;
  if (!strcmp(name, "vkDestroyInstance")) return (PFN_vkVoidFunction)L_DestroyInstance;
  if (!strcmp(name, "vkCreateDevice")) return (PFN_vkVoidFunction)L_CreateDevice;
  if (!strcmp(name, "vkGetDeviceProcAddr")) return (PFN_vkVoidFunction)vkGetDeviceProcAddr;
  if (!inst) return NULL;
  Inst *i = inst_of(inst);
  if (!i) return NULL;
  PFN_vkVoidFunction next = i->gipa(inst, name);
#define HOOK_INSTANCE(n) if (!strcmp(name, "vk" #n)) return next ? (PFN_vkVoidFunction)L_##n : NULL;
  DEVICE_CALLS(HOOK_INSTANCE)
  return next;
}
EXPORT VKAPI_ATTR VkResult VKAPI_CALL vkNegotiateLoaderLayerInterfaceVersion(VkNegotiateLayerInterface *p) {
  if (p->loaderLayerInterfaceVersion > 2) p->loaderLayerInterfaceVersion = 2;
  p->pfnGetInstanceProcAddr = vkGetInstanceProcAddr; p->pfnGetDeviceProcAddr = vkGetDeviceProcAddr; p->pfnGetPhysicalDeviceProcAddr = NULL;
  return VK_SUCCESS;
}
