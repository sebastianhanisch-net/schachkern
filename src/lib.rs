//! Rechenkern der Linie „Schachengine“: ein Kern für die Demos (Python) und die Spielwiese (WebAssembly).
pub mod bewertung;
mod bits;
pub mod brett;
pub mod daten;
pub mod netz;
pub mod partie;
pub mod suche;

#[cfg(feature = "python")]
mod python;

#[cfg(target_arch = "wasm32")]
mod web;
