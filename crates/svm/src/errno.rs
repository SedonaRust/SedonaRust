//! errno values and `strerror` texts as the original prints them.
//!
//! The reference VM is an i686 Linux/glibc program, so a printed errno is a
//! Linux number and its text is glibc's.  On another host (macOS) the
//! system's numbers and messages differ; the natives translate the host's
//! errno with [`linux_errno`] and print [`strerror`].  On Linux both are the
//! identity / the same text.

/// The Linux errno for a host errno value (identity on Linux; a host value
/// with no Linux counterpart is returned unchanged).
pub fn linux_errno(host: i32) -> i32 {
    #[cfg(target_os = "linux")]
    {
        host
    }
    #[cfg(not(target_os = "linux"))]
    {
        HOST_TO_LINUX.iter().find(|(h, _)| *h == host).map_or(host, |(_, l)| *l)
    }
}

#[cfg(not(target_os = "linux"))]
const HOST_TO_LINUX: &[(i32, i32)] = &[
    (libc::EPERM, 1),
    (libc::ENOENT, 2),
    (libc::ESRCH, 3),
    (libc::EINTR, 4),
    (libc::EIO, 5),
    (libc::ENXIO, 6),
    (libc::E2BIG, 7),
    (libc::ENOEXEC, 8),
    (libc::EBADF, 9),
    (libc::ECHILD, 10),
    (libc::EAGAIN, 11),
    (libc::ENOMEM, 12),
    (libc::EACCES, 13),
    (libc::EFAULT, 14),
    (libc::ENOTBLK, 15),
    (libc::EBUSY, 16),
    (libc::EEXIST, 17),
    (libc::EXDEV, 18),
    (libc::ENODEV, 19),
    (libc::ENOTDIR, 20),
    (libc::EISDIR, 21),
    (libc::EINVAL, 22),
    (libc::ENFILE, 23),
    (libc::EMFILE, 24),
    (libc::ENOTTY, 25),
    (libc::ETXTBSY, 26),
    (libc::EFBIG, 27),
    (libc::ENOSPC, 28),
    (libc::ESPIPE, 29),
    (libc::EROFS, 30),
    (libc::EMLINK, 31),
    (libc::EPIPE, 32),
    (libc::EDOM, 33),
    (libc::ERANGE, 34),
    (libc::EDEADLK, 35),
    (libc::ENAMETOOLONG, 36),
    (libc::ENOLCK, 37),
    (libc::ENOSYS, 38),
    (libc::ENOTEMPTY, 39),
    (libc::ELOOP, 40),
    (libc::ENOMSG, 42),
    (libc::EIDRM, 43),
    (libc::ENOSTR, 60),
    (libc::ENODATA, 61),
    (libc::ETIME, 62),
    (libc::ENOSR, 63),
    (libc::EREMOTE, 66),
    (libc::ENOLINK, 67),
    (libc::EPROTO, 71),
    (libc::EMULTIHOP, 72),
    (libc::EBADMSG, 74),
    (libc::EOVERFLOW, 75),
    (libc::EILSEQ, 84),
    (libc::EUSERS, 87),
    (libc::ENOTSOCK, 88),
    (libc::EDESTADDRREQ, 89),
    (libc::EMSGSIZE, 90),
    (libc::EPROTOTYPE, 91),
    (libc::ENOPROTOOPT, 92),
    (libc::EPROTONOSUPPORT, 93),
    (libc::ESOCKTNOSUPPORT, 94),
    (libc::EOPNOTSUPP, 95),
    (libc::ENOTSUP, 95),
    (libc::EPFNOSUPPORT, 96),
    (libc::EAFNOSUPPORT, 97),
    (libc::EADDRINUSE, 98),
    (libc::EADDRNOTAVAIL, 99),
    (libc::ENETDOWN, 100),
    (libc::ENETUNREACH, 101),
    (libc::ENETRESET, 102),
    (libc::ECONNABORTED, 103),
    (libc::ECONNRESET, 104),
    (libc::ENOBUFS, 105),
    (libc::EISCONN, 106),
    (libc::ENOTCONN, 107),
    (libc::ESHUTDOWN, 108),
    (libc::ETOOMANYREFS, 109),
    (libc::ETIMEDOUT, 110),
    (libc::ECONNREFUSED, 111),
    (libc::EHOSTDOWN, 112),
    (libc::EHOSTUNREACH, 113),
    (libc::EALREADY, 114),
    (libc::EINPROGRESS, 115),
    (libc::ESTALE, 116),
    (libc::EDQUOT, 122),
    (libc::ECANCELED, 125),
    (libc::EOWNERDEAD, 130),
    (libc::ENOTRECOVERABLE, 131),
];

/// glibc's `strerror(errnum)` for a Linux errno (from the i686 glibc of
/// the reference build).
pub fn strerror(errnum: i32) -> String {
    match usize::try_from(errnum).ok().and_then(|i| GLIBC_MESSAGES.get(i)) {
        Some(msg) => msg.to_string(),
        None => format!("Unknown error {}", errnum),
    }
}

/// `strerror` of the host error `e`, as glibc words it.
pub fn io_strerror(e: &std::io::Error) -> String {
    match e.raw_os_error() {
        Some(n) => strerror(linux_errno(n)),
        None => e.to_string(),
    }
}

const GLIBC_MESSAGES: [&str; 134] = [
    "Success", // 0
    "Operation not permitted", // 1
    "No such file or directory", // 2
    "No such process", // 3
    "Interrupted system call", // 4
    "Input/output error", // 5
    "No such device or address", // 6
    "Argument list too long", // 7
    "Exec format error", // 8
    "Bad file descriptor", // 9
    "No child processes", // 10
    "Resource temporarily unavailable", // 11
    "Cannot allocate memory", // 12
    "Permission denied", // 13
    "Bad address", // 14
    "Block device required", // 15
    "Device or resource busy", // 16
    "File exists", // 17
    "Invalid cross-device link", // 18
    "No such device", // 19
    "Not a directory", // 20
    "Is a directory", // 21
    "Invalid argument", // 22
    "Too many open files in system", // 23
    "Too many open files", // 24
    "Inappropriate ioctl for device", // 25
    "Text file busy", // 26
    "File too large", // 27
    "No space left on device", // 28
    "Illegal seek", // 29
    "Read-only file system", // 30
    "Too many links", // 31
    "Broken pipe", // 32
    "Numerical argument out of domain", // 33
    "Numerical result out of range", // 34
    "Resource deadlock avoided", // 35
    "File name too long", // 36
    "No locks available", // 37
    "Function not implemented", // 38
    "Directory not empty", // 39
    "Too many levels of symbolic links", // 40
    "Unknown error 41", // 41
    "No message of desired type", // 42
    "Identifier removed", // 43
    "Channel number out of range", // 44
    "Level 2 not synchronized", // 45
    "Level 3 halted", // 46
    "Level 3 reset", // 47
    "Link number out of range", // 48
    "Protocol driver not attached", // 49
    "No CSI structure available", // 50
    "Level 2 halted", // 51
    "Invalid exchange", // 52
    "Invalid request descriptor", // 53
    "Exchange full", // 54
    "No anode", // 55
    "Invalid request code", // 56
    "Invalid slot", // 57
    "Unknown error 58", // 58
    "Bad font file format", // 59
    "Device not a stream", // 60
    "No data available", // 61
    "Timer expired", // 62
    "Out of streams resources", // 63
    "Machine is not on the network", // 64
    "Package not installed", // 65
    "Object is remote", // 66
    "Link has been severed", // 67
    "Advertise error", // 68
    "Srmount error", // 69
    "Communication error on send", // 70
    "Protocol error", // 71
    "Multihop attempted", // 72
    "RFS specific error", // 73
    "Bad message", // 74
    "Value too large for defined data type", // 75
    "Name not unique on network", // 76
    "File descriptor in bad state", // 77
    "Remote address changed", // 78
    "Can not access a needed shared library", // 79
    "Accessing a corrupted shared library", // 80
    ".lib section in a.out corrupted", // 81
    "Attempting to link in too many shared libraries", // 82
    "Cannot exec a shared library directly", // 83
    "Invalid or incomplete multibyte or wide character", // 84
    "Interrupted system call should be restarted", // 85
    "Streams pipe error", // 86
    "Too many users", // 87
    "Socket operation on non-socket", // 88
    "Destination address required", // 89
    "Message too long", // 90
    "Protocol wrong type for socket", // 91
    "Protocol not available", // 92
    "Protocol not supported", // 93
    "Socket type not supported", // 94
    "Operation not supported", // 95
    "Protocol family not supported", // 96
    "Address family not supported by protocol", // 97
    "Address already in use", // 98
    "Cannot assign requested address", // 99
    "Network is down", // 100
    "Network is unreachable", // 101
    "Network dropped connection on reset", // 102
    "Software caused connection abort", // 103
    "Connection reset by peer", // 104
    "No buffer space available", // 105
    "Transport endpoint is already connected", // 106
    "Transport endpoint is not connected", // 107
    "Cannot send after transport endpoint shutdown", // 108
    "Too many references: cannot splice", // 109
    "Connection timed out", // 110
    "Connection refused", // 111
    "Host is down", // 112
    "No route to host", // 113
    "Operation already in progress", // 114
    "Operation now in progress", // 115
    "Stale file handle", // 116
    "Structure needs cleaning", // 117
    "Not a XENIX named type file", // 118
    "No XENIX semaphores available", // 119
    "Is a named type file", // 120
    "Remote I/O error", // 121
    "Disk quota exceeded", // 122
    "No medium found", // 123
    "Wrong medium type", // 124
    "Operation canceled", // 125
    "Required key not available", // 126
    "Key has expired", // 127
    "Key has been revoked", // 128
    "Key was rejected by service", // 129
    "Owner died", // 130
    "State not recoverable", // 131
    "Operation not possible due to RF-kill", // 132
    "Memory page has hardware error", // 133
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linux_numbers_and_glibc_texts() {
        assert_eq!(linux_errno(libc::ENAMETOOLONG), 36);
        assert_eq!(linux_errno(libc::EADDRNOTAVAIL), 99);
        assert_eq!(linux_errno(libc::ENOENT), 2);
        assert_eq!(strerror(36), "File name too long");
        assert_eq!(strerror(99), "Cannot assign requested address");
        assert_eq!(strerror(75), "Value too large for defined data type");
        assert_eq!(strerror(0), "Success");
        assert_eq!(strerror(-1), "Unknown error -1");
        assert_eq!(strerror(200), "Unknown error 200");
        let e = std::io::Error::from_raw_os_error(libc::ELOOP);
        assert_eq!(io_strerror(&e), "Too many levels of symbolic links");
    }
}
