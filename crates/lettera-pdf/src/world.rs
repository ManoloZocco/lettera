//! What Typst sees: a source, the fonts, the pictures.

use typst::diag::{FileError, FileResult};
use typst::foundations::{Bytes, Datetime, Duration};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World};

use crate::source::picture_name;
use crate::{Error, Resources};

pub(crate) struct Pages {
    library: LazyHash<Library>,
    book: LazyHash<FontBook>,
    fonts: Vec<Font>,
    source: Source,
    pictures: Vec<(FileId, Bytes)>,
}

fn file(name: &str) -> Result<FileId, Error> {
    let path = VirtualPath::new(name).map_err(|_| Error(format!("the name {name} is not good")))?;
    Ok(FileId::new(RootedPath::new(VirtualRoot::Project, path)))
}

impl Pages {
    pub(crate) fn new(resources: &Resources) -> Result<Self, Error> {
        let fonts = resources.fonts.iter();
        let fonts: Vec<Font> = fonts
            .flat_map(|data| Font::iter(Bytes::new(data.clone())))
            .collect();
        let pictures = resources.pictures.iter();
        let pictures = pictures
            .map(|(src, data)| Ok((file(&picture_name(src))?, Bytes::new(data.clone()))))
            .collect::<Result<_, Error>>()?;
        Ok(Pages {
            library: LazyHash::new(Library::default()),
            book: LazyHash::new(FontBook::from_fonts(&fonts)),
            fonts,
            source: Source::new(file("/main.typ")?, String::new()),
            pictures,
        })
    }

    pub(crate) fn set_source(&mut self, text: String) {
        self.source = Source::new(self.source.id(), text);
    }
}

impl World for Pages {
    fn library(&self) -> &LazyHash<Library> {
        &self.library
    }

    fn book(&self) -> &LazyHash<FontBook> {
        &self.book
    }

    fn main(&self) -> FileId {
        self.source.id()
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.source.id() {
            Ok(self.source.clone())
        } else {
            Err(FileError::AccessDenied)
        }
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        let picture = self.pictures.iter().find(|(own, _)| *own == id);
        picture
            .map(|(_, data)| data.clone())
            .ok_or(FileError::AccessDenied)
    }

    fn font(&self, index: usize) -> Option<Font> {
        self.fonts.get(index).cloned()
    }

    fn today(&self, _: Option<Duration>) -> Option<Datetime> {
        None
    }
}
