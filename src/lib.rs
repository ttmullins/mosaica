//! Mosaica: an overlay mosaic crochet studio.
//!
//! The engine modules (`pattern`, `convert`, `written`, `library`, `yarn`, `pdf`, `store`)
//! know nothing about the user interface, which lives in `app`.
pub mod app;
pub mod art;
pub mod catalog;
pub mod chartpdf;
pub mod convert;
pub mod library;
pub mod pattern;
pub mod pdf;
pub mod project;
pub mod photo;
pub mod quality;
pub mod ravelry;
pub mod ravelry_account;
pub mod scenes;
pub mod store;
pub mod woodcut;
pub mod written;
pub mod yarn;
