#include <linux/bpf.h>
#include <linux/pkt_cls.h>

#define SEC(name) __attribute__((section(name), used))
#define __uint(name, val) int (*name)[val]
#define __type(name, val) typeof(val) *name

static void *(*bpf_map_lookup_elem)(void *map, const void *key) = (void *)1;
static __u64 (*bpf_ktime_get_ns)(void) = (void *)5;
static __u32 (*bpf_get_prandom_u32)(void) = (void *)7;
static long (*bpf_skb_store_bytes)(struct __sk_buff *skb, __u32 offset, const void *from, __u32 len, __u64 flags) = (void *)9;
static long (*bpf_clone_redirect)(struct __sk_buff *skb, __u32 ifindex, __u64 flags) = (void *)13;
static long (*bpf_skb_load_bytes)(const void *skb, __u32 offset, void *to, __u32 len) = (void *)26;

#if __BYTE_ORDER__ == __ORDER_LITTLE_ENDIAN__
#define IPV4 0x0008
#else
#define IPV4 0x0800
#endif

enum mode {
    MODE_OFF = 0,
    MODE_DROP = 1,
    MODE_CORRUPT = 2,
    MODE_DUPLICATE = 3,
    MODE_DELAY = 4,
    MODE_PARTITION = 5,
};

struct config {
    __u32 mode;
    __u32 percent;
    __u32 target;
    __u32 delay_ms;
    __u32 offset;
    __u32 ingress;
    __u32 header;
    __u32 pad;
};

struct {
    __uint(type, BPF_MAP_TYPE_ARRAY);
    __uint(max_entries, 1);
    __type(key, __u32);
    __type(value, struct config);
} BF_CONFIG SEC(".maps");

static int hits_target(struct __sk_buff *skb, struct config *c)
{
    __u32 addr = 0;
    if (c->target == 0) {
        return 1;
    }
    if (skb->protocol != IPV4) {
        return 0;
    }
    __u32 at = c->header + (c->ingress ? 12 : 16);
    if (bpf_skb_load_bytes(skb, at, &addr, 4) != 0) {
        return 0;
    }
    return addr == c->target;
}

SEC("classifier")
int bf_net(struct __sk_buff *skb)
{
    __u32 key = 0;
    struct config *c = bpf_map_lookup_elem(&BF_CONFIG, &key);
    if (!c || c->mode == MODE_OFF) {
        return TC_ACT_UNSPEC;
    }
    if (!hits_target(skb, c)) {
        return TC_ACT_UNSPEC;
    }
    if (c->mode == MODE_PARTITION) {
        return TC_ACT_SHOT;
    }
    if ((bpf_get_prandom_u32() % 100) >= c->percent) {
        return TC_ACT_UNSPEC;
    }
    if (c->mode == MODE_DROP) {
        return TC_ACT_SHOT;
    }
    if (c->mode == MODE_CORRUPT) {
        __u32 len = skb->len;
        __u8 byte = 0;
        if (len == 0) {
            return TC_ACT_UNSPEC;
        }
        __u32 at = c->offset % len;
        if (bpf_skb_load_bytes(skb, at, &byte, 1) == 0) {
            byte ^= 0xff;
            bpf_skb_store_bytes(skb, at, &byte, 1, 0);
        }
        return TC_ACT_UNSPEC;
    }
    if (c->mode == MODE_DUPLICATE && !c->ingress) {
        bpf_clone_redirect(skb, skb->ifindex, 0);
        return TC_ACT_UNSPEC;
    }
    if (c->mode == MODE_DELAY && !c->ingress) {
        skb->tstamp = bpf_ktime_get_ns() + (__u64)c->delay_ms * 1000000;
        return TC_ACT_UNSPEC;
    }
    return TC_ACT_UNSPEC;
}

char LICENSE[] SEC("license") = "GPL";
