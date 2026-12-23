import 'dart:async';

import 'package:flutter/foundation.dart';

import 'vault_channel.dart';

enum VaultPhase { loading, none, list, locked, replaced, open, failed }

/// A folder the person went into; the vault's own folder is the first one.
typedef VaultFolder = ({String id, String name});

/// What the Vault tab shows. It outlives the tab, so a file that is on its way while another tab is open still gets its
/// answer. It holds names and sizes, and never a passphrase or a key.
class VaultModel extends ChangeNotifier {
  VaultModel(this.channel) {
    _listening = channel.status.listen(_statusChanged, onError: _failed);
  }

  final VaultChannel channel;
  late final StreamSubscription<VaultStatus> _listening;
  var _disposed = false;
  var _refreshes = 0;

  var phase = VaultPhase.loading;

  /// Why [phase] is `failed`.
  Object? failure;

  /// The largest file of a new vault, once the vaults are known.
  int? maxFileBytes;

  /// The vaults the person can open, as last listed.
  var vaults = const <ListedVault>[];

  /// The vault that is open or whose page is shown; it stays when that vault locks.
  ListedVault? chosen;

  /// The name of a vault that was chosen and is no longer there.
  String? gone;

  var path = const <VaultFolder>[];

  /// The rows of the last folder of [path]; null while they are read.
  List<VaultEntry>? entries;

  /// The rows could not be read.
  Object? listFailure;

  var transfers = const <VaultTransfer>[];

  /// Files that were not added or saved, since the person last did something.
  var problems = const <VaultProblem>[];

  @override
  void dispose() {
    _disposed = true;
    unawaited(_listening.cancel());
    super.dispose();
  }

  void _changed(VoidCallback change) {
    if (_disposed) return;
    change();
    notifyListeners();
  }

  /// The vault can lock without the screen: after five minutes away from the app, or with a sign-out.
  void _statusChanged(VaultStatus status) => _changed(() {
    transfers = status.transfers;
    if (phase == VaultPhase.open && !status.open) _closed(VaultPhase.locked);
  });

  void _closed(VaultPhase next) {
    phase = next;
    path = const [];
    entries = null;
    listFailure = null;
  }

  void _failed(Object error) => _changed(() {
    _closed(VaultPhase.failed);
    failure = error;
  });

  /// Looks at the vault again: when the tab or the app comes to the front, and after a change of state.
  Future<void> refresh() async {
    final turn = ++_refreshes;
    try {
      final state = await channel.state();
      // A later look has the newer answer.
      if (turn != _refreshes) return;
      _changed(() {
        switch (state) {
          case ClosedVaults():
            _listed(state);
          case OpenVault(:final vault, :final root):
            chosen = vault;
            if (path.firstOrNull?.id != root) path = [(id: root, name: vault.name)];
            phase = VaultPhase.open;
        }
      });
      if (state is OpenVault) await list();
    } on VaultError catch (e) {
      if (turn == _refreshes) _failed(e);
    }
  }

  void _listed(ClosedVaults state) {
    vaults = state.vaults;
    maxFileBytes = state.maxFileBytes;
    final before = chosen;
    chosen = vaults.where((vault) => vault.id == before?.id && !vault.inTrash).firstOrNull;
    if (chosen == null) {
      gone = before?.name ?? gone;
      _closed(vaults.isEmpty ? VaultPhase.none : VaultPhase.list);
    } else if (phase != VaultPhase.replaced) {
      // Neither time nor another tab makes the warning about a replaced vault go away.
      _closed(VaultPhase.locked);
    }
  }

  void choose(ListedVault vault) => _changed(() {
    chosen = vault;
    gone = null;
    problems = const [];
    _closed(VaultPhase.locked);
  });

  /// From the page of a vault back to the list, which may have changed meanwhile. A vault that is still being opened stays
  /// locked.
  void leave() {
    _changed(() {
      chosen = null;
      problems = const [];
      _closed(VaultPhase.list);
    });
    unawaited(lock());
  }

  /// Reads the folder; what is shown stays until the answer is there.
  Future<void> list() async {
    final folder = path.lastOrNull?.id;
    if (folder == null) return;
    bool current() => path.lastOrNull?.id == folder;
    try {
      final listed = await channel.list(folder);
      if (!current()) return;
      _changed(() {
        entries = listed;
        listFailure = null;
      });
    } on VaultError catch (e) {
      if (!current()) return;
      if (e.code == 'NotFound' && path.length == 1) {
        // The vault itself was erased or is no longer shared: the list says so.
        await lock();
        return;
      }
      _changed(() {
        entries = null;
        listFailure = e;
      });
    }
  }

  void enter(VaultEntry folder) => _go([...path, (id: folder.id, name: folder.name ?? '')]);

  void up() => _go(path.sublist(0, path.length - 1));

  void _go(List<VaultFolder> to) {
    _changed(() {
      path = to;
      entries = null;
      listFailure = null;
      problems = const [];
    });
    unawaited(list());
  }

  /// Opens the chosen vault, or answers why it stays closed.
  Future<VaultError?> unlock(String secret, {required bool recovery}) async {
    final vault = chosen!.id;
    try {
      await (recovery ? channel.unlockWithRecovery(vault, secret) : channel.unlock(vault, secret));
    } on VaultError catch (e) {
      // The person has left the page of this vault meanwhile.
      if (chosen?.id != vault) return null;
      if (e.code == 'NotTheKnownVault') {
        _changed(() => _closed(VaultPhase.replaced));
        return null;
      }
      if (const {'NotSignedIn', 'NoVault', 'NotOffered'}.contains(e.code)) await refresh();
      return e;
    }
    _changed(() => problems = const []);
    await refresh();
    return null;
  }

  /// "The server was restored from a backup."
  Future<void> acceptReplaced() async {
    try {
      await channel.forgetKnownVault();
      _changed(() => _closed(VaultPhase.locked));
    } on VaultError catch (e) {
      _failed(e);
    }
  }

  /// The vaults are read again: the person's rights may have changed since.
  Future<void> lock() async {
    await channel.lock();
    await refresh();
  }

  Future<void> add() {
    final folder = path.last.id;
    return _move(channel.addFile(folder), adding: true, folder: folder);
  }

  Future<void> save(VaultEntry entry) => _move(channel.saveFile(entry.id), adding: false);

  Future<void> _move(Future<void> work, {required bool adding, String? folder}) async {
    final vault = chosen?.id;
    _changed(() => problems = const []);
    try {
      await work;
    } on VaultError catch (e) {
      if (e.code != 'Cancelled' && chosen?.id == vault) {
        _changed(() => problems = [...problems, VaultProblem(adding: adding, error: e)]);
      }
      return;
    }
    if (path.lastOrNull?.id == folder) await list();
  }

  Future<void> cancel(VaultTransfer transfer) => channel.cancelTransfer(transfer.id);

  Future<VaultError?> rename(VaultEntry entry, String name) => _edit(() => channel.rename(entry.id, name));

  Future<VaultError?> delete(VaultEntry entry) => _edit(() => channel.delete(entry.id));

  /// Null when it worked. The folder is read again also after a refusal: it may have changed elsewhere.
  Future<VaultError?> _edit(Future<void> Function() change) async {
    VaultError? refused;
    try {
      await change();
    } on VaultError catch (e) {
      refused = e;
    }
    if (path.isNotEmpty) await list();
    return refused;
  }
}

/// A file that was not added or saved.
class VaultProblem {
  const VaultProblem({required this.adding, required this.error});

  final bool adding;
  final VaultError error;
}
