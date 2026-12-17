import 'dart:async';

import 'package:flutter/foundation.dart';

import 'vault_channel.dart';

enum VaultPhase { loading, none, locked, replaced, open, failed }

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

  var phase = VaultPhase.loading;

  /// Why [phase] is `failed`.
  Object? failure;

  /// The largest file of a new vault, while there is none.
  int? maxFileBytes;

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
    try {
      final state = await channel.state();
      // Only "I made a new vault" leaves this one.
      if (phase == VaultPhase.replaced && state is LockedVault) return;
      _changed(() {
        switch (state) {
          case NoVault(maxFileBytes: final limit):
            _closed(VaultPhase.none);
            maxFileBytes = limit;
          case LockedVault():
            _closed(VaultPhase.locked);
          case OpenVault(:final root):
            if (path.firstOrNull?.id != root) path = [(id: root, name: 'Vault')];
            phase = VaultPhase.open;
        }
      });
      if (state is OpenVault) await list();
    } on VaultError catch (e) {
      _failed(e);
    }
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

  /// Opens the vault, or answers why it stays closed.
  Future<VaultError?> unlock(String secret, {required bool recovery}) async {
    try {
      await (recovery ? channel.unlockWithRecovery(secret) : channel.unlock(secret));
    } on VaultError catch (e) {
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

  /// "I made a new vault, or the server was restored."
  Future<void> acceptReplaced() async {
    try {
      await channel.forgetKnownVault();
      _changed(() => _closed(VaultPhase.locked));
    } on VaultError catch (e) {
      _failed(e);
    }
  }

  Future<void> lock() => channel.lock();

  Future<void> add() {
    final folder = path.last.id;
    return _move(channel.addFile(folder), adding: true, folder: folder);
  }

  Future<void> save(VaultEntry entry) => _move(channel.saveFile(entry.id), adding: false);

  Future<void> _move(Future<void> work, {required bool adding, String? folder}) async {
    _changed(() => problems = const []);
    try {
      await work;
    } on VaultError catch (e) {
      if (e.code != 'Cancelled') {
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
