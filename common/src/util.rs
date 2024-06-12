#[inline]
pub unsafe fn load_slot0(p: *const i32) -> (i32, i32, i32) {
    let a: i32;
    let b: i32;
    let c: i32;
    #[cfg(target(arch = "arm"))]
    {
        core::arch::asm!(
            "ldmia {0}, {{r0, r1, r2}}",
            in(reg) p, lateout("r0") a, out("r1") b, out("r2") c,
            options(pure, nostack, readonly, preserves_flags),
        );
    }
    #[cfg(not(target(arch = "arm")))]
    {
        a = p.add(0).read();
        b = p.add(1).read();
        c = p.add(2).read();
    }
    (a, b, c)
}

#[inline]
pub unsafe fn load_slot1(p: *const i32) -> (i32, i32, i32) {
    let a: i32;
    let b: i32;
    let c: i32;
    #[cfg(target(arch = "arm"))]
    {
        core::arch::asm!(
            "ldmia {0}, {{r3, r4, r5}}",
            in(reg) p, lateout("r3") a, out("r4") b, out("r5") c,
            options(pure, nostack, readonly, preserves_flags),
        );
    }
    #[cfg(not(target(arch = "arm")))]
    {
        a = p.add(0).read();
        b = p.add(1).read();
        c = p.add(2).read();
    }
    (a, b, c)
}

#[inline]
pub unsafe fn load_slot2(p: *const i32) -> (i32, i32, i32) {
    let a: i32;
    let b: i32;
    let c: i32;
    #[cfg(target(arch = "arm"))]
    {
        core::arch::asm!(
            "ldmia {0}, {{r7, r8, r9}}",
            in(reg) p, lateout("r7") a, out("r8") b, out("r9") c,
            options(pure, nostack, readonly, preserves_flags),
        );
    }
    #[cfg(not(target(arch = "arm")))]
    {
        a = p.add(0).read();
        b = p.add(1).read();
        c = p.add(2).read();
    }
    (a, b, c)
}

#[inline]
pub unsafe fn store_slot0(p: *mut i32, a: i32, b: i32, c: i32) {
    #[cfg(target(arch = "arm"))]
    {
        core::arch::asm!(
            "stmia {0}, {{r0, r1, r2}}",
            in(reg) p, in("r0") a, in("r1") b, in("r2") c,
            options(nostack, preserves_flags),
        );
    }
    #[cfg(not(target(arch = "arm")))]
    {
        p.add(0).write(a);
        p.add(1).write(b);
        p.add(2).write(c);
    }
}

#[inline]
pub unsafe fn store_i16_slot0(p: *mut i16, a: i16, b: i16, c: i16) {
    // #[cfg(target(arch = "arm"))]
    // {
    //     core::arch::asm!(
    //         "stmia {0}, {{r0, r1, r2}}",
    //         in(reg) p, in("r0") a, in("r1") b, in("r2") c,
    //         options(nostack, preserves_flags),
    //     );
    // }
    // #[cfg(not(target(arch = "arm")))]
    {
        p.add(0).write(a);
        p.add(1).write(b);
        p.add(2).write(c);
    }
}

#[inline]
pub unsafe fn mla(mut sum: i32, x: i32, y: i32) -> i32 {
    #[cfg(target(arch = "arm"))]
    {
        core::arch::asm!(
            "mla {0}, {1}, {2}, {0}",
            inlateout(reg) sum, in(reg) x, in(reg) y,
            options(pure, nostack, nomem, preserves_flags),
        );
    }
    #[cfg(not(target(arch = "arm")))]
    {
        sum += x * y;
    }
    sum
}
