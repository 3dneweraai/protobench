//! Draws the blink example, or a project of a file:
//! `still out.png [night|day] [lit] [file=project.json]`

use protobench_project::Project;
use protobench_view::{Frame, Look, Scene, Thing, headless};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let example = args.iter().find_map(|a| a.strip_prefix("example="));
    let example = example.unwrap_or("blink");
    let file = args.iter().find_map(|a| a.strip_prefix("file="));
    let file = file.map_or_else(
        || format!("examples/{example}/{example}.json"),
        str::to_owned,
    );
    let text = std::fs::read_to_string(file)?;
    let project = Project::read(&text)?;
    let scene = Scene::new(&project);
    let size = (1600, 1000);
    let lit = args.iter().any(|a| a == "lit");
    let mut camera = scene.view(1.6);
    if args.iter().any(|a| a == "near") {
        camera.target = glam::Vec3::new(122.0, 8.0, 26.0);
        camera.distance = 95.0;
        camera.pitch = 0.6;
    }
    if args.iter().any(|a| a == "board") {
        camera.target = glam::Vec3::new(36.0, 5.0, 25.0);
        camera.distance = 118.0;
        camera.pitch = 1.05;
        camera.yaw = 0.0;
    }
    if args.iter().any(|a| a == "corner") {
        camera.target = glam::Vec3::new(58.0, 6.0, 24.0);
        camera.distance = 62.0;
        camera.pitch = 0.6;
        camera.yaw = 0.7;
    }
    if args.iter().any(|a| a == "nano") {
        camera.target = glam::Vec3::new(108.0, 10.0, 26.0);
        camera.distance = 72.0;
        camera.pitch = 0.95;
        camera.yaw = 0.0;
    }
    let frame = Frame {
        camera: &camera,
        look: if args.iter().any(|a| a == "day") {
            Look::Day
        } else {
            Look::Night
        },
        lamps: &[f32::from(u8::from(lit)); 16],
        pressed: &[lit],
        spins: &[40.0, 60.0, 20.0],
        screens: &[],
        panels: &[],
        pictures: &[],
        hidden: &[],
        focus: if args.iter().any(|a| a == "focus") {
            &[
                Thing::Wire(0),
                Thing::Part(0),
                Thing::Part(1),
                Thing::Wire(3),
                Thing::Wire(2),
            ]
        } else {
            &[]
        },
    };
    let pixels = headless(&scene, size, &frame)?;
    image::save_buffer(&args[1], &pixels, size.0, size.1, image::ColorType::Rgba8)?;
    Ok(())
}
