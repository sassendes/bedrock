#include <linux/bpf.h>

#define SEC(name) __attribute__((section(name), used))
#define __uint(name, val) int (*name)[val]
#define __type(name, val) typeof(val) *name

static void *(*bpf_map_lookup_elem)(void *map, const void *key) = (void *)1;
static __u32 (*bpf_get_prandom_u32)(void) = (void *)7;
static long (*bpf_override_return)(void *regs, __u64 rc) = (void *)58;

struct config {
    __u32 percent;
    __u32 pad;
    __s64 rc;
};

struct {
    __uint(type, BPF_MAP_TYPE_ARRAY);
    __uint(max_entries, 1);
    __type(key, __u32);
    __type(value, struct config);
} BF_FAULT SEC(".maps");

SEC("kprobe")
int bf_fault(void *ctx)
{
    __u32 key = 0;
    struct config *c = bpf_map_lookup_elem(&BF_FAULT, &key);
    if (!c) {
        return 0;
    }
    if ((bpf_get_prandom_u32() % 100) < c->percent) {
        bpf_override_return(ctx, (__u64)c->rc);
    }
    return 0;
}

char LICENSE[] SEC("license") = "GPL";
