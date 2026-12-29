// Entries: the title's memory shown at a second address of this process, and that undone.
#include "entries.h"
#include <mach/mach.h>
#include <mach/mach_vm.h>
#include <sys/mman.h>

// Aliases `[src, src + size)` onto `[target, target + size)`.
uint32_t alias_title_memory(void *p)
{
    struct vm_remap_args *a = p;
    mach_vm_address_t at = a->target;
    vm_prot_t now = 0, most = 0;
    kern_return_t kr = mach_vm_remap(mach_task_self(), &at, a->size, 0, (int)a->flags, mach_task_self(), a->src,
                                     FALSE, &now, &most, VM_INHERIT_COPY);
    a->kr = (uint32_t)kr;
    a->out_addr = at;
    a->ok = kr == KERN_SUCCESS && at == a->target;
    return 0;
}

// Puts fresh private zeroed pages at `[target, target + size)`.
uint32_t detach_title_memory(void *p)
{
    struct vm_detach_args *a = p;
    void *at = (void *)a->target;
    a->ok = mmap(at, a->size, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_FIXED | MAP_ANON, -1, 0) == at;
    return 0;
}
