#include <linux/bpf.h>
#include <linux/pkt_cls.h>

#define SEC(name) __attribute__((section(name), used))

SEC("classifier")
int bf_tail_pass(struct __sk_buff *skb)
{
    return TC_ACT_OK;
}

SEC("classifier")
int bf_tail_drop(struct __sk_buff *skb)
{
    return TC_ACT_SHOT;
}

char LICENSE[] SEC("license") = "GPL";
