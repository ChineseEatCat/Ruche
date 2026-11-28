// Tauri simulé pour le test de fumée : les commandes ne répondent jamais (la page reste dans son état initial).
const never = () => new Promise<never>(() => {});
export const invoke = never;
export const listen = () => Promise.resolve(() => {});
export const emit = never;
export const load = never;
export const getVersion = never;
export const homeDir = never;
export const openUrl = never;
export const revealItemInDir = never;
export const sendNotification = () => {};
const handle = { onDragDropEvent: listen, listen, setSize: never, setPosition: never, innerSize: never, scaleFactor: never };
export const getCurrentWindow = () => handle;
export const getCurrentWebview = () => handle;
