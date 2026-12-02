//
// Port of src/kits/serial/native/serial_SerialPort.h
//

pub const PARITY_DISABLED: i32 = 0;

/** Value of parity field for no parity */
pub const PARITY_NONE: i32 = 0;

/** Value of parity field for odd parity */
pub const PARITY_ODD: i32 = 1;

/** Value of parity field for even parity */
pub const PARITY_EVEN: i32 = 2;

/** Value of parity field for mark parity */
pub const PARITY_MARK: i32 = 3;

/** Value of parity field for space parity */
pub const PARITY_SPACE: i32 = 4;

/** Value of rtsLevel field if RTS should initially be low (active high) */
pub const RTS_LOW: i32 = 0;

/** Value of rtsLevel field if RTS should initially be high (active low) */
pub const RTS_HIGH: i32 = 1;
