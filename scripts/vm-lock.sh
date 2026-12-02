# The machine-wide VM lock for shell scripts; source it, then
#
#   take_vm_lock || exit 1
#
# Every run of a Rust or C VM that binds the fixed ports (UDP 1876: the SOX tests,
# sedonacert and the oracle scripts; TCP 1972 / UDP 1973: svm x86-test.scode -test) holds
# it.  It is an flock(2) on the regular file $TMPDIR/sedona-vm.lock (/tmp when TMPDIR is
# unset), the same lock as the Rust tests' VmLock (crates/sedona-sox/tests/common/mod.rs,
# crates/sedonacert/tests/common/mod.rs, crates/svm/tests/common/mod.rs,
# crates/sedonac/src/test/abstract_sox_test.rs).
#
# macOS has no flock(1), so python3 locks the shell's file descriptor 9: an flock belongs
# to the open file description, so it stays held by fd 9 after python exits, and by every
# child that inherits fd 9 (a VM started in the background keeps the port, and the lock,
# until it exits).  The kernel releases it when the last such descriptor is closed, also
# when the holder is killed: there are no stale locks.  release_vm_lock (or exit) releases
# it.  A shell that holds the lock must not run a Rust test or script that takes it again
# (a second open of the file is a second lock, which waits for the first): take it in a
# subshell around the VM run instead.  The file is never removed; the holder writes its pid
# into it for the "waiting" message only (bash 3.2 has no BASHPID, so a holder in a
# subshell writes its parent's pid there).

VM_LOCK="${TMPDIR:-/tmp}"
VM_LOCK="${VM_LOCK%/}/sedona-vm.lock"

take_vm_lock() {
  command -v python3 >/dev/null || { echo "python3 is needed for the VM lock" >&2; return 1; }
  exec 9>>"$VM_LOCK" || { echo "cannot open VM lock $VM_LOCK" >&2; return 1; }
  if ! python3 -B -c 'import fcntl; fcntl.flock(9, fcntl.LOCK_EX | fcntl.LOCK_NB)' 2>/dev/null; then
    echo "waiting for VM lock $VM_LOCK (owner pid $(cat "$VM_LOCK" 2>/dev/null)) ..." >&2
    python3 -B -c 'import fcntl; fcntl.flock(9, fcntl.LOCK_EX)' \
      || { echo "cannot lock $VM_LOCK" >&2; exec 9>&-; return 1; }
  fi
  : > "$VM_LOCK"
  echo "${BASHPID:-$$}" >&9
}

release_vm_lock() {
  exec 9>&-
}
