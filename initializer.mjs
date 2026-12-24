// Trunk calls these while it downloads and starts the wasm. The screen itself, including the
// error handling, is in index.html, so it also works if this file cannot be loaded.
export default function initializer() {
  return {
    onStart: () => {},
    onProgress: ({ current, total }) => window.loadingScreen.progress(current, total),
    onComplete: () => window.loadingScreen.starting(),
    onSuccess: () => {},
    onFailure: (error) => window.loadingScreen.fail(error),
  };
}
