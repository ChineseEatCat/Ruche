import { randomBytes, timingSafeEqual } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { extname, join, normalize, resolve } from "node:path";
import { fileURLToPath } from "node:url";
// src/sync.ts
var KINDS = [
	"entities",
	"assocs",
	"inherits",
	"constraints"
];
var list = (m, k) => m[k] ?? [];
function applyPatch(m, p) {
	const out = {
		...m,
		name: p.name ?? m.name
	};
	const del = new Set(p.del);
	for (const k of KINDS) {
		const sets = p.set.filter((s) => s.k === k);
		let l = list(m, k);
		if (!sets.length && !l.some((o) => del.has(o.id))) continue;
		l = l.filter((o) => !del.has(o.id));
		for (const { o } of sets) {
			const i = l.findIndex((x) => x.id === o.id);
			if (i < 0) l.push(o);
			else l[i] = o;
		}
		out[k] = l;
	}
	return out;
}
function isPatch(p) {
	const x = p;
	return !!x && typeof x.id === "string" && (x.name === void 0 || typeof x.name === "string") && Array.isArray(x.set) && x.set.every((s) => KINDS.includes(s?.k) && typeof s.o?.id === "string") && Array.isArray(x.del) && x.del.every((d) => typeof d === "string");
}
// server/index.ts
var MAX_BODY = 20971520;
var ID = /^[0-9a-f]{16}$/;
var TYPES = {
	".html": "text/html; charset=utf-8",
	".js": "text/javascript",
	".css": "text/css",
	".svg": "image/svg+xml",
	".png": "image/png",
	".txt": "text/plain; charset=utf-8",
	".json": "application/json",
	".ico": "image/x-icon"
};
function start({ port = 8787, data = "server/data", dist = "dist", host = void 0 } = {}) {
	mkdirSync(data, { recursive: true });
	const rooms = /* @__PURE__ */ new Map();
	const file = (id) => join(data, `${id}.json`);
	const load = (id) => {
		if (!ID.test(id)) return;
		let r = rooms.get(id);
		if (!r && existsSync(file(id))) {
			const { key, mcd } = JSON.parse(readFileSync(file(id), "utf8"));
			r = {
				id,
				key,
				mcd,
				clients: /* @__PURE__ */ new Set()
			};
			rooms.set(id, r);
		}
		return r;
	};
	const write = (r) => writeFileSync(file(r.id), JSON.stringify({
		key: r.key,
		mcd: r.mcd
	}));
	const save = (r) => {
		r.timer ??= setTimeout(() => {
			r.timer = void 0;
			write(r);
		}, 1e3);
	};
	const flush = () => {
		for (const r of rooms.values()) if (r.timer) {
			clearTimeout(r.timer);
			r.timer = void 0;
			write(r);
		}
	};
	const send = (c, event, payload) => c.res.write(`event: ${event}\ndata: ${JSON.stringify(payload)}\n\n`);
	const users = (r) => [...r.clients].map((c) => c.name);
	const broadcast = (r, event, payload) => r.clients.forEach((c) => send(c, event, payload));
	const sameKey = (a, b) => a.length === b.length && timingSafeEqual(Buffer.from(a), Buffer.from(b));
	const body = (req) => new Promise((ok, fail) => {
		let size = 0;
		const chunks = [];
		req.on("data", (c) => {
			size += c.length;
			if (size > MAX_BODY) {
				fail(/* @__PURE__ */ new Error("too large"));
				req.destroy();
			} else chunks.push(c);
		});
		req.on("end", () => {
			try {
				ok(JSON.parse(Buffer.concat(chunks).toString("utf8")));
			} catch (e) {
				fail(e);
			}
		});
		req.on("error", fail);
	});
	const json = (res, status, payload) => {
		res.writeHead(status, { "content-type": "application/json" });
		res.end(payload === void 0 ? "" : JSON.stringify(payload));
	};
	const distDir = resolve(dist);
	const serveFile = (res, path) => {
		let f = normalize(join(distDir, decodeURIComponent(path)));
		if (!f.startsWith(distDir) || !existsSync(f) || statSync(f).isDirectory()) f = join(distDir, "index.html");
		if (!existsSync(f)) return json(res, 404, { error: "Application non construite : lancez « npm run build »." });
		res.writeHead(200, { "content-type": TYPES[extname(f)] ?? "application/octet-stream" });
		res.end(readFileSync(f));
	};
	const server = createServer(async (req, res) => {
		const url = new URL(req.url ?? "/", "http://x");
		const [, api, what, id, action] = url.pathname.split("/");
		if (api !== "api" || what !== "rooms") return req.method === "GET" ? serveFile(res, url.pathname) : json(res, 404);
		try {
			if (req.method === "POST" && !id) {
				const { mcd } = await body(req);
				if (!Array.isArray(mcd?.entities) || !Array.isArray(mcd?.assocs)) return json(res, 400, { error: "modèle invalide" });
				const r = {
					id: randomBytes(8).toString("hex"),
					key: randomBytes(16).toString("hex"),
					mcd,
					clients: /* @__PURE__ */ new Set()
				};
				rooms.set(r.id, r);
				write(r);
				return json(res, 201, {
					id: r.id,
					key: r.key
				});
			}
			const r = load(id);
			if (!r) return json(res, 404, { error: "modèle partagé introuvable" });
			if (req.method === "GET" && action === "events") {
				res.writeHead(200, {
					"content-type": "text/event-stream",
					"cache-control": "no-cache",
					connection: "keep-alive"
				});
				const c = {
					id: url.searchParams.get("client") ?? "",
					name: (url.searchParams.get("name") || "Anonyme").slice(0, 40),
					res
				};
				r.clients.add(c);
				send(c, "init", {
					mcd: r.mcd,
					users: users(r)
				});
				broadcast(r, "users", users(r));
				const ping = setInterval(() => res.write(":\n\n"), 25e3);
				req.on("close", () => {
					clearInterval(ping);
					r.clients.delete(c);
					broadcast(r, "users", users(r));
				});
				return;
			}
			if (req.method === "POST" && action === "patch") {
				if (!sameKey(url.searchParams.get("key") ?? "", r.key)) return json(res, 403, { error: "lecture seule" });
				const p = await body(req);
				if (!isPatch(p)) return json(res, 400, { error: "modification invalide" });
				r.mcd = applyPatch(r.mcd, p);
				save(r);
				broadcast(r, "patch", {
					patch: p,
					from: url.searchParams.get("client") ?? ""
				});
				return json(res, 204);
			}
			json(res, 404);
		} catch {
			json(res, 400, { error: "requête invalide" });
		}
	});
	server.listen(port, host);
	return {
		server,
		flush,
		close: () => new Promise((ok) => {
			flush();
			for (const r of rooms.values()) r.clients.forEach((c) => c.res.end());
			server.close(() => ok());
		})
	};
}
if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
	const port = Number(process.env.PORT) || 8787;
	const s = start({
		port,
		data: process.env.MERISE_DATA || "server/data",
		host: process.env.HOST || void 0
	});
	console.log(`Merise Studio : http://localhost:${port}`);
	const stop = () => {
		s.flush();
		process.exit(0);
	};
	process.on("SIGINT", stop);
	process.on("SIGTERM", stop);
}
export { start };
