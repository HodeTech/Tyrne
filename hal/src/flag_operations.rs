//! Internal operations shared by mapping flags and capability rights.

/// Defines the common operations for Tyrne's u32 flag sets.
///
/// The caller defines the named flags and how raw values enter the set.
#[doc(hidden)]
#[macro_export]
macro_rules! u32_flag_operations {
    ($flags:ident) => {
        impl $flags {
            /// Construct an empty flag set.
            #[must_use]
            #[inline]
            pub const fn empty() -> Self {
                Self::EMPTY
            }

            /// Return the raw bit pattern.
            #[must_use]
            pub const fn raw(self) -> u32 {
                self.0
            }

            /// Return `true` if every flag in `other` is set in `self`.
            #[must_use]
            #[inline]
            pub const fn contains(self, other: Self) -> bool {
                (self.0 & other.0) == other.0
            }

            /// Return the bitwise union of two flag sets.
            #[must_use]
            pub const fn union(self, other: Self) -> Self {
                Self(self.0 | other.0)
            }

            /// Return the bitwise intersection of two flag sets.
            #[must_use]
            pub const fn intersection(self, other: Self) -> Self {
                Self(self.0 & other.0)
            }

            /// Return `self` with every flag in `other` cleared.
            #[must_use]
            pub const fn difference(self, other: Self) -> Self {
                Self(self.0 & !other.0)
            }

            /// Return `true` if no flags are set.
            #[must_use]
            pub const fn is_empty(self) -> bool {
                self.0 == 0
            }
        }

        impl core::ops::BitOr for $flags {
            type Output = Self;
            fn bitor(self, rhs: Self) -> Self {
                self.union(rhs)
            }
        }

        impl core::ops::BitAnd for $flags {
            type Output = Self;
            fn bitand(self, rhs: Self) -> Self {
                self.intersection(rhs)
            }
        }

        impl core::ops::BitOrAssign for $flags {
            fn bitor_assign(&mut self, rhs: Self) {
                *self = *self | rhs;
            }
        }
    };
}
