//! "3Dで見る" window: the board as the fab will make it (the picture rebuilt from the exported
//! fabrication files, put on the top and bottom faces) with solids for every part. Drawn by a small
//! software rasteriser (`raster3d`): perspective projection, back-face culling and a depth buffer, so what is
//! nearer always hides what is behind it. When the window is drawn with wgpu, the picture is drawn on the GPU instead (`gpu.rs`, same
//! camera and look; the software picture stays for saving a PNG, the tests, and the switch). Hovering a part names it, clicking selects it in
//! the board editor.

use super::raster3d::{outline_part, Buffers, Paint, Picture, Vert, NO_PART};
use super::*;
use pcb_core::gerber_view::{BoardColors, Preview};
use pcb_core::model3d::{part_boxes, part_height_on, part_meshes, BodyShape, PartBox, PartMesh, BOARD_THICKNESS};

mod camera;
mod glow;
mod gpu;
mod heat;
mod picture;
mod scene;
#[cfg(test)]
mod tests;
mod window;

use camera::*;
use glow::*;
pub(crate) use heat::{heat_color, PartTemps};
use picture::*;
use scene::*;

/// Colour of the highlighted net, and how far (mm) it floats above the board so it wins the depth test.
const GLOW: [u8; 3] = [255, 60, 170];
const GLOW_LIFT: f64 = 0.05;
/// Makes the GPU's pipelines for the 3D view (once, when the window is made with wgpu); `msaa` is the sample count of egui's drawing.
pub(crate) fn gpu_init(rs: &eframe::egui_wgpu::RenderState, msaa: u32) {
    gpu::init(rs, msaa);
}

/// Largest zoom (the scroll wheel and "選択部品へ寄る" share it).
const MAX_ZOOM: f32 = 30.0;

pub(super) struct View3d {
    pub(super) open: bool,
    yaw: f32,
    pitch: f32,
    zoom: f32,
    pan: Vec2,
    spin: bool,
    /// The picture has been turned or zoomed once: the how-to line over it is not shown any more.
    touched: bool,
    show_parts: bool,
    show_names: bool,
    mask: bool,
    silk: bool,
    scene: Option<Scene>,
    error: Option<String>,
    /// Rebuild the scene on the next frame (set when the window opens).
    stale: bool,
    /// The part under the pointer in the last picture (drawn brighter in the next one).
    hover: Option<usize>,
    /// Changes whenever the scene or its pictures change, so a kept picture is not reused for another.
    generation: u32,
    /// The last picture, kept while nothing that shows in it changes.
    cache: Option<Cached>,
    /// The net drawn in colour on the board, and the net of the editor's selection last followed (so picking
    /// another net in the list is not undone by the same selection every frame).
    net: Option<String>,
    followed: Option<String>,
    /// A part to move the camera to on the next frame.
    focus: Option<usize>,
    /// The case height check: on/off and the room above the top face and below the bottom face (mm).
    check_height: bool,
    limit_top: f64,
    limit_bottom: f64,
    /// The inside size of the case (width, depth in mm; 0 = not given).
    case_w: f64,
    case_d: f64,
    /// Where the board sits in the case (E2): the middle, against the connectors' walls, or against walls picked.
    case_toward: pcb_core::case::Toward,
    /// A picture SolidCraft is making in the background (E8): the file it goes to, when done.
    sc_picture: Option<std::thread::JoinHandle<Result<std::path::PathBuf, String>>>,
    /// Draw on the GPU when it is there (the switch in the window; off = the software picture).
    use_gpu: bool,
    /// How the GPU paints the faces, and whether it darkens creases and corners (ambient occlusion).
    look: gpu::Look,
    ao: bool,
    /// The scene as GPU vertex data, kept while the scene and what shows in it stay the same.
    gpu_geometry: Option<std::sync::Arc<gpu::Geometry>>,
    /// Paint the parts by temperature, the temperatures handed over from the schematic, and a request to work them out there.
    heat_on: bool,
    temps: Option<PartTemps>,
    /// What the board's faces are painted with: (the heat map's serial, the moment, mask, silk); `None`: their own pictures.
    board_heat: Option<(u64, Option<usize>, bool, bool)>,
    heat_request: bool,
    /// The other boards of a multi-board project where they stand, in this board's frame (set by the app: `set_view3d_others`).
    others: Vec<pcb_core::mesh::Mesh3d>,
    /// The board is one built by hand, shown by the prototype tab (`breadboard/board3d.rs`): only what goes for such a board is in the
    /// window.
    hand: bool,
    /// The parts of that board that run into each other (`breadboard/clash.rs`), drawn in `CLASH`.
    clash: Vec<(String, String)>,
    /// The colours of the board itself.
    colors: BoardColors,
}

/// A finished picture of the scene: what it was drawn for, the image, and the part at each pixel.
struct Cached {
    key: PictureKey,
    tex: egui::TextureHandle,
    ids: Vec<u32>,
    size: [usize; 2],
}

#[derive(PartialEq)]
struct PictureKey {
    camera: [u32; 5],
    size: [usize; 2],
    parts: bool,
    hover: Option<usize>,
    selected: Option<usize>,
    generation: u32,
    /// Drawn coarsely (while the view is being dragged or zoomed) or fully.
    draft: bool,
}

/// The colour of parts that run into each other, in the 3D window and on the prototype tab's board (not red: an LED is).
pub(crate) const CLASH: [u8; 3] = [178, 70, 240];

impl Default for View3d {
    fn default() -> Self {
        Self { open: false, yaw: 0.0, pitch: 0.9, zoom: 1.0, pan: Vec2::ZERO, spin: false, touched: false, show_parts: true, show_names: false, mask: true, silk: true, scene: None, error: None, stale: true, hover: None, generation: 0, cache: None, net: None, followed: None, focus: None, check_height: false, limit_top: 15.0, limit_bottom: 5.0, case_w: 0.0, case_d: 0.0, case_toward: Default::default(), sc_picture: None, use_gpu: true, gpu_geometry: None, look: gpu::Look::Color, ao: true, heat_on: false, temps: None, board_heat: None, heat_request: false, others: vec![], hand: false, clash: vec![], colors: BoardColors::default() }
    }
}

impl BoardEditor {
    /// Opens (and rebuilds) the 3D window.
    pub fn open_view3d(&mut self) {
        self.view3d.open = true;
        self.view3d.stale = true;
    }

    /// Draws the 3D view on the GPU (when there is one) or with the software picture (`--3d-cpu`).
    pub fn view3d_use_gpu(&mut self, on: bool) {
        self.view3d.use_gpu = on;
    }

    /// The GPU's look: white (`--3d-look clay`) or the colours, and the ambient occlusion on or off (`--3d-ao 0`).
    /// Turns the 3D view (`--3d-cam yaw,pitch,zoom` for screenshots): yaw and pitch in degrees, zoom 1 = the whole board.
    pub fn view3d_camera(&mut self, yaw_deg: f32, pitch_deg: f32, zoom: f32) {
        self.view3d.yaw = yaw_deg.to_radians();
        self.view3d.pitch = pitch_deg.to_radians();
        self.view3d.zoom = zoom.clamp(0.2, MAX_ZOOM);
        self.view3d.touched = true;
    }

    /// The other boards of a multi-board project to draw with this one (in this board's frame; empty: none).
    pub fn set_view3d_others(&mut self, others: Vec<pcb_core::mesh::Mesh3d>) {
        if let Some(sc) = self.view3d.scene.as_mut() {
            sc.set_others(&others);
        }
        self.view3d.others = others;
        self.view3d.generation += 1;
    }

    /// Shows a board built by hand (the prototype tab's own viewer: a board made from the layout, its wires and solder as meshes): the
    /// view, the case and its settings stay as they are when the board changes. `clash`: the pairs of parts that run into each other.
    pub(crate) fn show_hand_built(&mut self, mut board: Board, extra: Vec<pcb_core::mesh::Mesh3d>, colors: BoardColors, clash: Vec<(String, String)>) {
        board.case3d = self.board.case3d.take();
        self.board = board;
        self.selected = None;
        let v = &mut self.view3d;
        (v.hand, v.colors, v.stale, v.hover) = (true, colors, true, None);
        (v.others, v.clash) = (extra, clash);
    }

    /// Whether the 3D window is open, and the net lit in it.
    pub(crate) fn view3d_state(&self) -> (bool, Option<&str>) {
        (self.view3d.open, self.view3d.net.as_deref())
    }

    /// The part clicked in the 3D window since the last call.
    pub(crate) fn take_view3d_pick(&mut self) -> Option<String> {
        match self.selected.take() {
            Some(Item::Part(i)) => self.board.parts.get(i).map(|p| p.refdes.clone()),
            _ => None,
        }
    }

    /// Turns on the case check with the case's inside (`--3d-case w,d,top,bottom` for screenshots): width, depth, the room above
    /// and below the board (mm).
    pub fn view3d_case(&mut self, w: f64, d: f64, top: f64, bottom: f64) {
        let v = &mut self.view3d;
        (v.check_height, v.case_w, v.case_d, v.limit_top, v.limit_bottom) = (true, w, d, top, bottom);
    }

    pub fn view3d_look(&mut self, clay: bool, ao: bool) {
        self.view3d.look = if clay { gpu::Look::Clay } else { gpu::Look::Color };
        self.view3d.ao = ao;
    }

    /// Whether the 3D window asked for the schematic's self-heating to be worked out (taken once).
    pub(crate) fn take_heat_request(&mut self) -> bool {
        std::mem::take(&mut self.view3d.heat_request)
    }

    /// Whether the 3D window paints the parts by temperature (the App hands the temperatures over only then).
    pub(crate) fn view3d_wants_heat(&self) -> bool {
        self.view3d.open && self.view3d.heat_on
    }

    /// Picks the net to light in the 3D view (`--3d-net`, for screenshots).
    pub fn set_view3d_net(&mut self, net: &str) {
        self.view3d.net = Some(net.to_string());
    }

    /// Recomputes the copper of the highlighted net (after the scene was rebuilt or another net was picked).
    fn apply_net_glow(&mut self) {
        // with the finish on, the highlighted copper is the finished one
        let finished = self.finished();
        let glow = match (&self.view3d.net, &finished) {
            (Some(n), Some(f)) => net_glow(&f.board, &pcb_core::drc::connectivity(&f.board), n, &f.patches),
            (Some(n), None) => net_glow(&self.board, &self.cached_connectivity(), n, &[]),
            (None, _) => vec![],
        };
        if let Some(sc) = &mut self.view3d.scene {
            sc.glow = glow;
        }
        self.view3d.generation += 1;
    }
}
