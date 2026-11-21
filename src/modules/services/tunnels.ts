import { listen } from "@tauri-apps/api/event";
import { setState, toast } from "../../lib/store";
import { tunnelList, tunnelStart, type TunnelInfo } from "../../lib/tauri";

export const loadTunnels = () => tunnelList().then((tunnels) => setState({ tunnels }), () => {});

/** Rust prévient quand un partage démarre, s'arrête ou tombe. */
export const listenTunnels = () => {
  loadTunnels();
  return listen("tunnels-changed", () => loadTunnels());
};

export const copyLink = (url: string) => navigator.clipboard.writeText(url).then(() => toast(`Lien copié : ${url}`), () => toast(url));

/** Démarre le partage puis copie l'adresse publique. */
export async function share(target: { project?: string; port?: number }): Promise<TunnelInfo | null> {
  toast("Ouverture du partage…");
  try {
    const t = await tunnelStart(target);
    copyLink(t.url);
    return t;
  } catch (e) {
    toast(`Partage impossible : ${e}`);
    return null;
  }
}
