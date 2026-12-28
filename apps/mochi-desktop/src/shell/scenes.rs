//! Scenes and copies of the settings, as files. Everything that asks the person something.

use super::events::{asking, report};
use super::music::{ask_line, tell};
use super::*;
use crate::ask;
use crate::history::Kind as Used;
use crate::setups::{self, Arrangement, SceneFile, tidy_name};
use crate::studio::designer::{Step, Subject};

/// The folder for the scenes of the person, beside the settings.
pub(super) fn folder(file: &std::path::Path) -> PathBuf {
    file.with_file_name("scenes")
}

impl Shell {
    /// Reads the list of own scenes again.
    pub(super) fn refresh_scenes(&mut self) {
        (self.scene_files, self.scenes) = setups::mine(&folder(&self.file)).into_iter().unzip();
    }

    /// Puts a scene on the desktop. What the person had made is kept for later.
    pub(super) fn use_scene(&mut self, scene: &Arrangement) -> Result<()> {
        let known: Vec<Arrangement> = self.scenes.iter().map(|file| file.scene.clone()).collect();
        scene.apply(&mut self.settings, &known);
        self.show_scene()
    }

    pub(super) fn show_scene(&mut self) -> Result<()> {
        self.refresh_design();
        self.follow_clipboard();
        self.make_cards()?;
        self.place()?;
        self.redraw_gallery();
        self.save();
        Ok(())
    }

    /// With places that fit on any screen.
    fn portable(&self, scene: &Arrangement) -> Arrangement {
        scene.portable(&self.outside.rooms())
    }

    /// What is on the desk of the designer, or the desktop itself.
    fn draft(&self) -> (Subject, Arrangement) {
        let desk = self.gallery.as_ref().map(|gallery| &gallery.studio.desk);
        let draft = desk.and_then(|desk| Some((desk.subject, desk.draft.clone()?)));
        draft.unwrap_or_else(|| (Subject::Desktop, Arrangement::of(&self.settings)))
    }

    fn open_mine(&mut self, name: &str) {
        self.refresh_scenes();
        let index = self.scenes.iter().position(|scene| scene.name == name);
        if let Some((gallery, index)) = self.gallery.as_mut().zip(index) {
            gallery.studio.desk.open(Subject::Mine(index));
        }
        self.redraw_gallery();
    }
}

pub(super) fn chosen(step: Step) {
    match step {
        Step::Use => use_draft(),
        Step::Save => save(),
        Step::SaveAs => save_as(),
        Step::Rename(index) => rename(index),
        Step::Copy => copy(),
        Step::Forget(index) => forget(index),
        Step::Export => export(),
        Step::Bring => bring(),
        Step::Folder => {
            with(|s| apps::open(&folder(&s.file).to_string_lossy()));
        }
    }
}

fn use_draft() {
    report(with(|s| {
        let (subject, scene) = s.draft();
        match subject {
            Subject::Setup(setup) => s.remember(Used::Scene, setup.slug().to_owned()),
            Subject::Mine(index) => {
                if let Some(name) = s.scenes.get(index).map(|scene| scene.name.clone()) {
                    s.remember(Used::Mine, name);
                }
            }
            Subject::Desktop => {}
        }
        s.use_scene(&scene)?;
        // From here on the picture shows the desktop itself, and steps can still go back.
        if let Some(gallery) = &mut s.gallery {
            let desk = &mut gallery.studio.desk;
            desk.settle();
            if subject == Subject::Desktop {
                desk.open(Subject::Desktop);
            }
        }
        Ok(())
    }));
}

/// Writes a scene, and says so if that does not work.
fn keep(file: &SceneFile) -> bool {
    let kept = with(|s| {
        let scene = s.portable(&file.scene);
        let file = SceneFile { name: file.name.clone(), scene };
        file.write(&folder(&s.file)).map_err(|error| error.to_string())?;
        s.open_mine(&file.name);
        Ok::<(), String>(())
    });
    if let Some(Err(error)) = kept {
        tell("The scene was not saved", &error);
        return false;
    }
    true
}

/// A name that no other scene has yet.
fn free_name(name: &str) -> String {
    let taken = with(|s| s.scenes.iter().map(|scene| scene.name.to_lowercase()).collect::<Vec<_>>());
    let taken = taken.unwrap_or_default();
    let numbers = (2..).map(|number| format!("{name} {number}"));
    let mut all = std::iter::once(name.to_owned()).chain(numbers);
    all.find(|name| !taken.contains(&name.to_lowercase())).unwrap_or_default()
}

fn save() {
    let now = with(|s| {
        let (Subject::Mine(index), scene) = s.draft() else { return None };
        Some(SceneFile { name: s.scenes.get(index)?.name.clone(), scene })
    });
    match now.flatten() {
        Some(file) => {
            keep(&file);
        }
        None => save_as(),
    }
}

fn save_as() {
    let Some((_, scene)) = with(|s| s.draft()) else { return };
    let note = "It is kept as a small file in the folder of MOCHI. Your notes, tasks and apps are not in it.";
    let Some(name) = ask_line("Save this scene", "Name of your scene", &free_name("My desktop"), note) else {
        return;
    };
    keep(&SceneFile { name: free_name(&tidy_name(&name)), scene });
}

fn rename(index: usize) {
    let Some((path, file)) =
        with(|s| Some((s.scene_files.get(index)?.clone(), s.scenes.get(index)?.clone()))).flatten()
    else {
        return;
    };
    let Some(name) = ask_line("Rename this scene", "New name", &file.name, "") else { return };
    let name = tidy_name(&name);
    if name != file.name {
        let name = free_name(&name);
        if keep(&SceneFile { name: name.clone(), ..file }) {
            // Only when the new one is there.
            let _ = std::fs::remove_file(path);
            with(|s| s.open_mine(&name));
        }
    }
}

fn copy() {
    let Some((subject, scene)) = with(|s| s.draft()) else { return };
    let name = with(|s| match subject {
        Subject::Mine(index) => s.scenes.get(index).map(|scene| scene.name.clone()),
        Subject::Setup(setup) => Some(setup.label().to_owned()),
        Subject::Desktop => None,
    });
    let name = name.flatten().unwrap_or_else(|| "My desktop".to_owned());
    keep(&SceneFile { name: free_name(&name), scene });
}

/// A question with "OK" and "Cancel", where the careful answer is the first one.
pub(super) fn sure(question: &str) -> bool {
    let text = HSTRING::from(question);
    asking(|owner| {
        let kind = MB_OKCANCEL | MB_ICONQUESTION | MB_DEFBUTTON2;
        // SAFETY: the strings outlive the call.
        (unsafe { MessageBoxW(Some(owner), &text, TITLE, kind) } == IDOK).then_some(())
    })
    .is_some()
}

fn forget(index: usize) {
    let Some((path, name)) =
        with(|s| Some((s.scene_files.get(index)?.clone(), s.scenes.get(index)?.name.clone()))).flatten()
    else {
        return;
    };
    let question =
        format!("Delete your scene \"{name}\"? This cannot be undone. Your desktop stays as it is.");
    if !sure(&question) {
        return;
    }
    if let Err(error) = std::fs::remove_file(path) {
        tell("The scene was not deleted", &error.to_string());
    }
    with(|s| {
        s.refresh_scenes();
        if let Some(gallery) = &mut s.gallery {
            gallery.studio.desk.open(Subject::Desktop);
        }
        s.redraw_gallery();
    });
}

fn export() {
    let Some((name, scene)) = with(|s| {
        let (subject, scene) = s.draft();
        let name = match subject {
            Subject::Mine(index) => s.scenes.get(index).map(|scene| scene.name.clone()),
            Subject::Setup(setup) => Some(setup.label().to_owned()),
            Subject::Desktop => None,
        };
        (name.unwrap_or_else(|| "My desktop".to_owned()), s.portable(&scene))
    }) else {
        return;
    };
    let Some(place) = asking(|owner| ask::place(owner, "Export this scene", &name, ("Scenes", "toml")))
    else {
        return;
    };
    let place = PathBuf::from(place);
    let name = place.file_stem().map_or(name, |stem| tidy_name(&stem.to_string_lossy()));
    let file = SceneFile { name, scene }.for_others();
    if let Err(error) = file.text().and_then(|text| std::fs::write(&place, text)) {
        tell("The scene was not exported", &error.to_string());
    }
}

fn bring() {
    let Some(place) = asking(|owner| ask::file(owner, "Choose a scene", "Scenes", &["toml"])) else { return };
    match SceneFile::read(std::path::Path::new(&place)) {
        // It is only looked at. Using it is another step.
        Ok(file) => {
            let name = free_name(&file.name);
            keep(&SceneFile { name, ..file });
        }
        Err(error) => tell("This file is not a scene", &error),
    }
}

/// Everything of the person in one file.
#[derive(serde::Deserialize, serde::Serialize)]
struct Copy {
    /// So a scene is not taken for a copy.
    mochi: String,
    settings: Settings,
    #[serde(default)]
    scenes: Vec<SceneFile>,
    #[serde(default)]
    themes: Vec<crate::verse::Saved>,
}

/// Larger files are something else.
const LARGEST: u64 = 4 * 1024 * 1024;

pub(super) fn backup() {
    let text = with(|s| {
        s.refresh_scenes();
        s.refresh_mine();
        let themes = s.verse.mine.iter().map(|(_, saved)| saved.clone()).collect();
        let mochi = env!("CARGO_PKG_VERSION").to_owned();
        toml::to_string(&Copy { mochi, settings: s.settings.clone(), scenes: s.scenes.clone(), themes })
    });
    let Some(Ok(text)) = text else {
        return tell("No copy was saved", "The settings could not be written as text.");
    };
    let place =
        asking(|owner| ask::place(owner, "Save a copy of everything", "MOCHI copy", ("Copies", "toml")));
    if let Some(place) = place
        && let Err(error) = std::fs::write(place, text)
    {
        tell("No copy was saved", &error.to_string());
    }
}

fn read_copy(place: &std::path::Path) -> std::result::Result<Copy, String> {
    let size = std::fs::metadata(place).map_err(|error| error.to_string())?.len();
    if size > LARGEST {
        return Err("It is too large for a copy.".into());
    }
    let text = std::fs::read_to_string(place).map_err(|error| error.to_string())?;
    let mut copy: Copy = toml::from_str(&text).map_err(|error| error.message().to_owned())?;
    copy.settings.tame();
    Ok(copy)
}

pub(super) fn restore() {
    let Some(place) = asking(|owner| ask::file(owner, "Choose a copy", "Copies", &["toml"])) else { return };
    let copy = match read_copy(std::path::Path::new(&place)) {
        Ok(copy) => copy,
        Err(error) => return tell("This file is not a copy of MOCHI", &error),
    };
    let question = format!(
        "Take back the settings from this copy, with {} scenes and {} music themes?\n\nWhat you have now is kept \
         as \"desktop.toml.before\" in the folder of MOCHI. Scenes and themes with the same name are replaced.",
        copy.scenes.len(),
        copy.themes.len()
    );
    if !sure(&question) {
        return;
    }
    let done = with(|s| {
        s.save();
        let before = s.file.with_extension("toml.before");
        // Without the way back nothing is changed.
        std::fs::copy(&s.file, before).map_err(|error| error.to_string())?;
        for scene in &copy.scenes {
            scene.write(&folder(&s.file)).map_err(|error| error.to_string())?;
        }
        for theme in &copy.themes {
            theme.write(&super::music::mixes(&s.file)).map_err(|error| error.to_string())?;
        }
        // What MOCHI changed in Windows is about this PC, and must not be forgotten.
        let changed = std::mem::take(&mut s.settings.windows_changed);
        s.settings = Settings { windows_changed: changed, welcomed: true, ..copy.settings };
        s.refresh_scenes();
        s.refresh_mine();
        s.refresh_own();
        s.show_scene().map_err(|error| error.to_string())
    });
    if let Some(Err(error)) = done {
        tell("The copy was not taken back", &error);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::setups::Setup;

    #[test]
    fn a_copy_holds_everything_and_nothing_else_is_taken_for_one() {
        let folder = std::env::temp_dir().join(format!("mochi-copy-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("makes a folder");
        let mut settings = Settings::default();
        settings.own.note = "mine".into();
        Setup::Neon.scene().apply(&mut settings, &[]);
        let scene = SceneFile { name: "One".into(), scene: Setup::Data.scene() };
        let theme =
            crate::verse::Saved { name: "Two".into(), mix: crate::verse::Preset::ALL[2].mix(), stage: None };
        let copy = Copy {
            mochi: "x".into(),
            settings: settings.clone(),
            scenes: vec![scene.clone()],
            themes: vec![theme],
        };
        let place = folder.join("copy.toml");
        std::fs::write(&place, toml::to_string(&copy).expect("text")).expect("writes");
        let read = read_copy(&place).expect("reads");
        assert_eq!((&read.settings, &read.scenes[0], read.themes.len()), (&settings, &scene, 1));
        std::fs::write(&place, scene.text().expect("text")).expect("writes");
        assert!(read_copy(&place).is_err(), "a scene is not a copy");
        assert!(SceneFile::read(&place).is_ok());
        let _ = std::fs::remove_dir_all(folder);
    }
}
