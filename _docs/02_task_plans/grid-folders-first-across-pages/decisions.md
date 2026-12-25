# Decisions, loop 40

| id | what | why it is safe to accept unread | undo |
|----|------|--------------------------------|------|
| D1 | The children listing gets an optional `kind=folder`; the grid reads the folders after the loaded page with it. Not chosen: loading every page at once (10,000 files are several MB before the grid is right); folders first in the server's own order (changes the cursor every client pages by) | Reversible: an added query parameter, no stored data, no client depends on it. If wrong: folders appear with their page, as today. Standard: the same keyset page with one more filter (`src/components/02_tree/src/reader_repo.rs`). No critical resource is named | Drop the parameter and `FolderStore.loadFolders` |
| D2 | A new port method `list_folders` on `TreeReader` and `SharedTree`; `list_children` keeps its signature | An additive minor of `tree_reader.md`; every other caller is untouched | Drop the method |
| D3 | The list view keeps files and folders mixed by name | Not part of the request; nothing changes there | - |
