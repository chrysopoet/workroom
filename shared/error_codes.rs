// Copied from a shared source, where it is changed. Do not edit this copy: a hand edit is reported
// as drift. Include it at the top of the file that defines the error type:
// `include!("<relative path>/shared/error_codes.rs");`

/// The table of error codes: one row per outcome a caller can match. It generates the code of each
/// variant, the list `CODES` that the `schema` command prints, and `examples()` for the tests. The
/// generated match lists every row, so a new variant without one does not compile.
///
/// Three forms, by the first line:
///
/// - `Type;` then rows `pattern => "code", example;` generate `pub fn code(&self) -> &'static str`.
/// - `Type with exit;` then rows `pattern => "code", exit, example;` also generate
///   `pub fn exit_code(&self) -> u8`.
/// - `Type wrapping (patterns);` then rows as in the first form generate
///   `fn row_code(&self) -> Option<&'static str>`, `None` for the wrapped variants, whose codes come
///   from the tables of the errors they wrap.
macro_rules! error_codes {
    ($ty:ident with exit; $( $($pat:pat_param)|+ => $code:literal, $exit:literal, $example:expr; )*) => {
        impl $ty {
            /// The error's identity, as `--json` reports it. Scripts match it; it does not change.
            pub fn code(&self) -> &'static str {
                match self {
                    $( $($pat)|+ => $code, )*
                }
            }

            /// The exit code: 0 is never an error's.
            pub fn exit_code(&self) -> u8 {
                match self {
                    $( $($pat)|+ => $exit, )*
                }
            }
        }

        error_codes!(@list $ty; $( $code, $example; )*);
    };
    ($ty:ident wrapping ($($wrapped:pat_param)|+); $( $($pat:pat_param)|+ => $code:literal, $example:expr; )*) => {
        impl $ty {
            /// The code of a variant of this table, or `None` for a wrapped error.
            fn row_code(&self) -> Option<&'static str> {
                match self {
                    $( $($pat)|+ => Some($code), )*
                    $($wrapped)|+ => None,
                }
            }
        }

        error_codes!(@list $ty; $( $code, $example; )*);
    };
    ($ty:ident; $( $($pat:pat_param)|+ => $code:literal, $example:expr; )*) => {
        impl $ty {
            /// The error's identity, as `--json` reports it. Scripts match it; it does not change.
            pub fn code(&self) -> &'static str {
                match self {
                    $( $($pat)|+ => $code, )*
                }
            }
        }

        error_codes!(@list $ty; $( $code, $example; )*);
    };
    (@list $ty:ident; $( $code:literal, $example:expr; )*) => {
        /// Every code of this table. The `schema` command lists them.
        pub const CODES: &[&str] = &[$($code),*];

        #[cfg(test)]
        fn examples() -> Vec<($ty, &'static str)> {
            vec![$( ($example, $code) ),*]
        }
    };
}
