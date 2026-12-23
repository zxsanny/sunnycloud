//! Which parts of an office file belong to what. A part names others in a file of relations next to it.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ooxml_opc::{RetainedPackage, rezip_parts, unzip_parts};
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

const WORKBOOK: &str = "xl/workbook.xml";
/// The order Excel calculated in last. It makes a new one when there is none.
const CALCULATION_ORDER: &str = "xl/calcChain.xml";

/// The parts that may be missing once the sheets `gone`, one a line, were taken out: those that nothing else refers to,
/// and relations that lead to no part.
pub fn only_for(parts: &[(String, Vec<u8>)], gone: &str) -> HashSet<String> {
    let mut may_go = HashSet::from([CALCULATION_ORDER.to_owned()]);
    let files: HashMap<&str, &[u8]> = parts
        .iter()
        .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
        .collect();
    let to_nothing = |name: &str| {
        owner_of(name).is_some_and(|owner| targets(&files, &owner, &HashSet::new()).is_empty())
    };
    may_go.extend(
        files
            .keys()
            .filter(|name| to_nothing(name))
            .map(|name| (*name).to_owned()),
    );
    if gone.is_empty() {
        return may_go;
    }
    let gone: HashSet<String> = sheets(&files)
        .into_iter()
        .filter(|(name, _)| gone.lines().any(|gone| gone == name))
        .map(|(_, relation)| relation)
        .collect();
    let before = reached(&files, &HashSet::new());
    let after = reached(&files, &gone);
    for part in before.difference(&after) {
        may_go.insert(relations_of(part));
        may_go.insert(part.clone());
    }
    may_go
}

/// The file with its parts named as others refer to them, when some differ in capitals. Names are the same then, but the
/// engine takes such a part for missing. `None` when there is nothing to do.
pub(crate) fn with_names_as_referred(file: &[u8]) -> Result<Option<Vec<u8>>, String> {
    let package = RetainedPackage::new(Arc::from(file))?;
    let names: HashMap<String, &str> = package
        .parts()
        .map(|(name, _)| (name.to_lowercase(), name))
        .collect();
    let mut wrong = HashMap::new();
    for (at, (name, _)) in package.parts().enumerate() {
        let Some(owner) = owner_of(name) else {
            continue;
        };
        for relation in elements(&package.read(at)?, b"Relationship") {
            let target = resolve(&owner, &attribute(&relation, b"Target").unwrap_or_default());
            if let Some(name) = names.get(&target.to_lowercase())
                && **name != target
            {
                wrong.insert((*name).to_owned(), target);
            }
        }
    }
    if wrong.is_empty() {
        return Ok(None);
    }
    let parts: Vec<(String, Vec<u8>)> = unzip_parts(file)?
        .into_iter()
        .map(|(name, bytes)| (wrong.remove(&name).unwrap_or(name), bytes))
        .collect();
    rezip_parts(&parts).map(Some)
}

/// The sheets of the workbook: the name, whether it is hidden, and where its part is in the package.
pub(crate) fn sheet_parts(
    package: &RetainedPackage,
) -> Result<Vec<(String, bool, Option<usize>)>, String> {
    let at: HashMap<&str, usize> = package
        .parts()
        .enumerate()
        .map(|(at, (name, _))| (name, at))
        .collect();
    let read = |name: &str| at.get(name).map(|at| package.read(*at)).transpose();
    let relations = read(&relations_of(WORKBOOK))?.unwrap_or_default();
    let targets: HashMap<String, String> = elements(&relations, b"Relationship")
        .iter()
        .filter_map(|relation| Some((attribute(relation, b"Id")?, attribute(relation, b"Target")?)))
        .collect();
    let workbook = read(WORKBOOK)?.unwrap_or_default();
    let sheets = elements(&workbook, b"sheet");
    let sheets = sheets.iter().filter_map(|sheet| {
        let target = targets.get(&attribute(sheet, b"id")?)?;
        let part = at.get(resolve(WORKBOOK, target).as_str()).copied();
        let hidden = attribute(sheet, b"state").is_some_and(|state| state != "visible");
        Some((attribute(sheet, b"name")?, hidden, part))
    });
    Ok(sheets.collect())
}

/// Everything the file refers to, from its root on, but not through the `without` relations of the workbook.
fn reached(files: &HashMap<&str, &[u8]>, without: &HashSet<String>) -> HashSet<String> {
    let mut found = HashSet::new();
    let mut open = vec![String::new()];
    while let Some(part) = open.pop() {
        for target in targets(files, &part, without) {
            if found.insert(target.clone()) {
                open.push(target);
            }
        }
    }
    found
}

/// The parts that one refers to.
fn targets(files: &HashMap<&str, &[u8]>, part: &str, without: &HashSet<String>) -> Vec<String> {
    let relations = files.get(relations_of(part).as_str());
    let relations = relations.copied().unwrap_or_default();
    elements(relations, b"Relationship")
        .iter()
        .filter(|relation| {
            let id = attribute(relation, b"Id").unwrap_or_default();
            part != WORKBOOK || !without.contains(&id)
        })
        .map(|relation| resolve(part, &attribute(relation, b"Target").unwrap_or_default()))
        .filter(|target| files.contains_key(target.as_str()))
        .collect()
}

/// The names of the sheets, each with its relation.
fn sheets(files: &HashMap<&str, &[u8]>) -> Vec<(String, String)> {
    let workbook = files.get(WORKBOOK).copied().unwrap_or_default();
    elements(workbook, b"sheet")
        .iter()
        .filter_map(|sheet| Some((attribute(sheet, b"name")?, attribute(sheet, b"id")?)))
        .collect()
}

fn relations_of(part: &str) -> String {
    let (folder, name) = part.rsplit_once('/').unwrap_or(("", part));
    let slash = if folder.is_empty() { "" } else { "/" };
    format!("{folder}{slash}_rels/{name}.rels")
}

/// The part whose relations this one holds.
fn owner_of(relations: &str) -> Option<String> {
    let (folder, name) = relations.rsplit_once('/')?;
    let folder = folder.strip_suffix("_rels")?;
    Some(format!("{folder}{}", name.strip_suffix(".rels")?))
}

/// The part a relation of `from` points to.
fn resolve(from: &str, target: &str) -> String {
    let mut path: Vec<&str> = match target.strip_prefix('/') {
        Some(_) => Vec::new(),
        None => from
            .rsplit_once('/')
            .map_or_else(Vec::new, |(folder, _)| folder.split('/').collect()),
    };
    for step in target.split('/') {
        match step {
            "" | "." => {}
            ".." => {
                path.pop();
            }
            step => path.push(step),
        }
    }
    path.join("/")
}

/// The elements of this name, up to where the XML is broken.
fn elements<'a>(xml: &'a [u8], name: &[u8]) -> Vec<BytesStart<'a>> {
    let mut reader = Reader::from_reader(xml);
    let mut found = Vec::new();
    loop {
        match reader.read_event() {
            Ok(Event::Start(element) | Event::Empty(element)) => {
                if element.local_name().as_ref() == name {
                    found.push(element);
                }
            }
            Ok(Event::Eof) | Err(_) => return found,
            Ok(_) => {}
        }
    }
}

pub(crate) fn attribute(element: &BytesStart<'_>, name: &[u8]) -> Option<String> {
    element
        .attributes()
        .flatten()
        .find(|attribute| attribute.key.local_name().as_ref() == name)
        .and_then(|attribute| {
            let value = std::str::from_utf8(&attribute.value).ok()?;
            quick_xml::escape::unescape(value).ok().map(Into::into)
        })
}
