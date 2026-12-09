// Every request is relative to where the app is served from: the root of
// `tablr serve`, or a sub-path such as https://<user>.github.io/tablr/.
export const asset = (path) => new URL(path, document.baseURI).href;
