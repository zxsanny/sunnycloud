import '../../vault_channel.dart';
import '../../vault_model.dart';
import '../format.dart';

/// The limit is a round number of binary megabytes (100 MiB). As `100 MB` it is easier to read, and never too much.
String limitText(int limit) => limit < _mebibyte ? bytes(limit) : '${limit ~/ _mebibyte} MB';

const _mebibyte = 1024 * 1024;

const _damagedVault =
    'The vault could not be opened: its data on the server was changed or damaged. Ask the person who runs the server.';

/// What the person reads when a command of the vault failed. The words are those of the web page.
String vaultErrorText(Object error) => switch (error) {
  VaultError(:final code, :final limit, :final message) => switch (code) {
    'PassphraseTooShort' => 'Use at least 12 characters.',
    'PassphraseTooWeak' => 'Too easy to guess. Add more words, or use the suggested one.',
    'WrongPassphrase' => 'This passphrase does not open the vault.',
    'RecoveryKeyIncomplete' => 'This is not a complete recovery key. Check it for a typing error.',
    'WrongRecoveryKey' => 'This recovery key does not open the vault.',
    'VaultExists' => 'Your account has a vault already. Go back to open it.',
    'NotOffered' => 'This server has no vaults yet. They come with a newer version of the server.',
    'NoVault' => 'Your account has no vault any more.',
    'VaultDamaged' => _damagedVault,
    'VaultTooNew' => 'This vault was made by a newer version. Update the app.',
    'OutOfMemory' => 'The phone does not have enough free memory. Close some apps and try again.',
    'Locked' => 'The vault was locked.',
    'NameNotAllowed' => 'This name is not allowed. A name cannot be empty or have a slash (/) in it.',
    'NameTooLong' =>
      'This name is too long: a name in the vault can have up to $limit bytes (about $limit Latin letters).',
    'NameTaken' => 'The folder has this name already.',
    'FileTooLarge' => 'A file in the vault can be up to ${limitText(limit ?? 0)}.',
    'FileDamaged' => 'It was changed or damaged on the server.',
    'FileUnreadable' => 'It could not be read. Save it on this phone first, then add it.',
    'SaveFailed' => 'It could not be written to the place you chose.',
    'PhoneFull' => 'There is not enough free space on this phone.',
    'AccountFull' => 'Your storage on the server is full.',
    'ServerFull' => 'The server has no free space.',
    'NotFound' => 'It no longer exists.',
    'ChangedMeanwhile' => 'It was changed on another device. Look at it again first.',
    'ServerUnreachable' => 'The server does not answer. Check your connection.',
    'NotSignedIn' => 'Sign in again to use the vault.',
    'UpgradeRequired' => message ?? 'This version of the app is too old for the server.',
    _ => 'Something went wrong. Try again.',
  },
  _ => 'Something went wrong. Try again.',
};

/// `Holiday.mov was not added.` and why.
(String, String) problemText(VaultProblem problem) {
  final VaultProblem(:adding, :error) = problem;
  final size = error.size;
  final own = error.code == 'FileTooLarge' && size != null ? 'It is ${bytes(size)}. ' : '';
  return ('${error.name ?? 'The file'} was not ${adding ? 'added' : 'saved'}.', '$own${vaultErrorText(error)}');
}
