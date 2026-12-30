//! Consolidated layout integration tests.

#[path = "../common/mod.rs"]
mod common;
use common::*;
use rustgis_engine::{Project, Session, sample};
use serde_json::{Value, json};

mod layout_bivariate;
mod layout_colorbar;
mod layout_curved_lines;
mod layout_definition_query;
mod layout_extents;
mod layout_files;
mod layout_grid_step;
mod layout_grid_step_y;
mod layout_grid_type_steps;
mod layout_halos;
mod layout_import_reads;
mod layout_legend_counts;
mod layout_legend_row;
mod layout_legend_sizes;
mod layout_legend_subtitle;
mod layout_line_length;
mod layout_map_graticule;
mod layout_multi_grid;
mod layout_north_svg;
mod layout_open;
mod layout_panel_cut;
mod layout_panel_figures;
mod layout_profiles;
mod layout_publication_crs;
mod layout_publication_locators;
mod layout_publication_parts;
mod layout_report_text;
mod layout_scale_bar_numbers;
mod layout_scale_box;
mod layout_sections;
mod layout_table;
mod layout_text_halo;
mod layout_text_hatch;
mod layout_text_justify;
mod layout_text_markup;
mod layout_text_outline;
mod layout_typed_values;
mod rustgis_layouts;
