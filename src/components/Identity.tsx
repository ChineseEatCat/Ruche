import { useUserImage } from "../lib/files";
import { useApp } from "../lib/store";

/** Logo de l'application : image importée, sinon « R » sur dégradé violet. */
export function AppLogo({ size = 28 }: { size?: number }) {
  const url = useUserImage(useApp((s) => s.ui.appLogo));
  const style = { width: size, height: size };
  if (url) return <img src={url} style={style} className="flex-none rounded-[7px] object-cover" alt="" />;
  return (
    <div
      style={{ ...style, fontSize: size / 2 }}
      className="flex-none rounded-[7px] grid place-items-center font-bold text-white bg-gradient-to-br from-[#8f80ff] to-[#5b4ae6]"
    >
      R
    </div>
  );
}

/** Avatar du compte : image importée, sinon initiale du prénom. */
export function Avatar({ size = 30 }: { size?: number }) {
  const user = useApp((s) => s.user);
  const url = useUserImage(user.avatar);
  const style = { width: size, height: size };
  if (url) return <img src={url} style={style} className="flex-none rounded-full object-cover" alt="" />;
  return (
    <div
      style={{ ...style, fontSize: size * 0.43 }}
      className="flex-none rounded-full bg-surface-2 border border-border grid place-items-center font-semibold text-text"
    >
      {user.name.charAt(0).toUpperCase() || "?"}
    </div>
  );
}
