/// The server the app signs in to. A build for another one: `--dart-define=SC_SERVER_URL=https://…`.
const serverAddress = String.fromEnvironment('SC_SERVER_URL', defaultValue: 'https://drive.zxsanny.com');
