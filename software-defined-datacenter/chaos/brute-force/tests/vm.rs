use brute_force::host::Host;
use brute_force::weapons::Stomp;
use brute_force::weapons::reboot::RebootPlan;
use brute_force::weapons::sysrq::SysrqPlan;

fn inside_a_throwaway_vm() -> bool {
    std::env::var_os("BRUTE_FORCE_VM_TESTS").is_some()
}

#[test]
fn crash_the_kernel() {
    if !inside_a_throwaway_vm() {
        return;
    }
    let _ = SysrqPlan {
        key: 'c',
        meaning: "crash",
    }
    .strike(&Host::node());
    panic!("the kernel is still alive after sysrq c");
}

#[test]
fn reboot_the_machine() {
    if !inside_a_throwaway_vm() {
        return;
    }
    let _ = RebootPlan {
        command: libc::RB_AUTOBOOT,
        kind: "reboot",
    }
    .strike(&Host::node());
    panic!("the machine is still up after reboot");
}
