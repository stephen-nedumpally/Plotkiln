//! Ports of plotly.js's `src/components`: the parts of a figure that are
//! not a trace module or an axis but that several trace modules share.
//!
//! [`colorscale`] ports src/components/colorscale (the scale calc and the
//! colours it gives the points) and [`colorbar`] ports
//! src/components/colorbar/draw.js (phase 4, D4). Their defaults are in
//! `defaults/colorscale.rs`; the colour axes are
//! [`crate::native::model::FullFigure`]'s `color_axes`, the gradients go in
//! [`crate::native::draw::Defs`], and a colour bar is a margin pusher
//! (`plot.rs` `margin_pushers`).

pub mod colorbar;
pub mod colorscale;
