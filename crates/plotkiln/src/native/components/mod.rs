//! Ports of plotly.js's `src/components`: the parts of a figure that are
//! not a trace module or an axis but that several trace modules share.
//!
//! Empty for now. [`colorscale`] and [`colorbar`] are where the colour
//! scale (src/components/colorscale) and colour bar
//! (src/components/colorbar) ports go; the colour axes they read are
//! collected in [`crate::native::calc::CalcState`], the gradients they draw
//! go in [`crate::native::draw::Defs`], and a colour bar is a margin
//! pusher (`plot.rs` `margin_pushers`).

pub mod colorbar;
pub mod colorscale;
