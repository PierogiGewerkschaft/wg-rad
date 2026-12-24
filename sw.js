// Every release is cached as one complete set. The running app keeps using its own set until
// the next one is fully downloaded and verified, so files of two releases never mix.
// scripts/stamp-build.py fills in both constants at build time.
const BUILD_ID = "__BUILD_ID__";
const FILES = "__FILES__"; // { file name: integrity hash }

const PREFIX = "gluecksrad-";
const CACHE_NAME = `${PREFIX}build-${BUILD_ID}`;

async function install() {
  const names = await caches.keys();
  const cache = await caches.open(CACHE_NAME);
  try {
    await Promise.all(
      Object.entries(FILES).map(async ([name, integrity]) => {
        // "no-cache" revalidates, so files the page just downloaded are not sent again. The
        // integrity check rejects a file of another release, e.g. in the middle of a deploy.
        const response = await fetch(`./${name}`, { cache: "no-cache", integrity });
        if (!response.ok) throw new Error(`${name}: HTTP ${response.status}`);
        await cache.put(`./${name}`, response);
      }),
    );
  } catch (error) {
    await caches.delete(CACHE_NAME);
    throw error; // The previous release stays active; the browser tries again later.
  }
  // Up to v0.1.19 (caches "gluecksrad-v1" to "-v8") pages could not ask for an update and
  // their worker mixed releases, so replace that one without waiting.
  if (names.some((name) => /^gluecksrad-v\d+$/.test(name))) await self.skipWaiting();
}

async function activate() {
  // Other projects on the same github.io domain share this storage: only touch our caches.
  const names = await caches.keys();
  await Promise.all(
    names
      .filter((name) => name.startsWith(PREFIX) && name !== CACHE_NAME)
      .map((name) => caches.delete(name)),
  );
  await self.clients.claim();
}

async function respond(request) {
  const cache = await caches.open(CACHE_NAME);
  const cached = await cache.match(request.mode === "navigate" ? "./index.html" : request);
  if (cached) return cached;
  const response = await fetch(request);
  // Not part of the release set because few people need it; keep it once somebody does.
  if (response.ok && request.url.endsWith("/NotoEmoji-Regular.ttf")) {
    await cache.put(request, response.clone());
  }
  return response;
}

self.addEventListener("install", (event) => event.waitUntil(install()));
self.addEventListener("activate", (event) => event.waitUntil(activate()));
self.addEventListener("message", (event) => {
  if (event.data === "activate-update") self.skipWaiting();
});
self.addEventListener("fetch", (event) => {
  const { request } = event;
  if (request.method === "GET" && request.url.startsWith(self.registration.scope)) {
    event.respondWith(respond(request));
  }
});
