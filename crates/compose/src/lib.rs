//! The drawing side of the shell. Containers live in the system compositor, which animates
//! them on its own; what is inside them is painted with Direct2D only when it changes.
pub mod desktop;
pub mod effect;
pub mod gfx;
pub mod glass;
mod ink;
mod lens;
pub mod orb;
pub mod painter;
pub mod parts;
pub mod play;
pub mod thumbs;

pub use desktop::{Desktop, Scene};
pub use gfx::{Gfx, Layer};
pub use glass::{Amount, Backdrop, Glass, GlassStyle, Pane, Shape};
pub use orb::{Orb, Sky};
pub use painter::{Align, Bitmap, Painter, Step, TextStyle};
pub use thumbs::Preview;
