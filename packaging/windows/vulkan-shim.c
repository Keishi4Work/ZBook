// Thay thư viện nối của Vulkan: ggml chỉ gọi thẳng ba hàm này. Nạp vulkan-1.dll lúc chạy, để máy không có driver
// Vulkan vẫn nạp được thư viện giọng đọc rồi chạy bằng CPU, thay vì hỏng ngay từ lúc nạp.
#include <windows.h>

typedef void (*any_fn)(void);
typedef any_fn(__stdcall *get_proc)(void *, const char *);

static int __stdcall no_driver(void) {
    return -9; // VK_ERROR_INCOMPATIBLE_DRIVER
}

static get_proc loader(void) {
    static get_proc found;
    if (!found) {
        HMODULE lib = LoadLibraryExW(L"vulkan-1.dll", NULL, LOAD_LIBRARY_SEARCH_SYSTEM32);
        if (lib) found = (get_proc)(void *)GetProcAddress(lib, "vkGetInstanceProcAddr");
    }
    return found;
}

any_fn __stdcall vkGetInstanceProcAddr(void *instance, const char *name) {
    get_proc get = loader();
    return get ? get(instance, name) : (any_fn)(void *)no_driver;
}

static any_fn exported(const char *name) {
    HMODULE lib = GetModuleHandleW(L"vulkan-1.dll");
    return lib ? (any_fn)(void *)GetProcAddress(lib, name) : NULL;
}

// Hai hàm dưới chỉ được gọi khi đã có card, tức là vulkan-1.dll đã nạp xong
void __stdcall vkGetPhysicalDeviceFeatures2(void *device, void *features) {
    static void(__stdcall * call)(void *, void *);
    if (!call) call = (void(__stdcall *)(void *, void *))exported("vkGetPhysicalDeviceFeatures2");
    if (call) call(device, features);
}

void __stdcall vkCmdCopyBuffer(void *commands, unsigned long long from, unsigned long long to, unsigned count,
                               const void *regions) {
    static void(__stdcall * call)(void *, unsigned long long, unsigned long long, unsigned, const void *);
    if (!call) {
        call = (void(__stdcall *)(void *, unsigned long long, unsigned long long, unsigned, const void *))exported(
            "vkCmdCopyBuffer");
    }
    if (call) call(commands, from, to, count, regions);
}
