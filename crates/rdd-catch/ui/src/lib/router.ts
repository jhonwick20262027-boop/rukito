import { reactive } from "vue";

export type Route =
  | { name: "summary" }
  | { name: "issues" }
  | { name: "issue"; fingerprint: string }
  | { name: "webhooks" }
  | { name: "settings" };

export const route = reactive<{ current: Route }>({ current: fromHash(window.location.hash) });

function fromHash(hash: string): Route {
  const value = hash.replace(/^#\/?/, "");
  const segments = value.split("/").filter((segment) => segment.length > 0);
  if (segments[0] === "issues" && segments[1] !== undefined) {
    return { name: "issue", fingerprint: decodeURIComponent(segments[1]) };
  }
  switch (segments[0]) {
    case "issues":
      return { name: "issues" };
    case "webhooks":
      return { name: "webhooks" };
    case "settings":
      return { name: "settings" };
    default:
      return { name: "summary" };
  }
}

function toHash(next: Route): string {
  switch (next.name) {
    case "issues":
      return "#/issues";
    case "issue":
      return `#/issues/${encodeURIComponent(next.fingerprint)}`;
    case "webhooks":
      return "#/webhooks";
    case "settings":
      return "#/settings";
    default:
      return "#/summary";
  }
}

export function navigate(next: Route): void {
  route.current = next;
  window.location.hash = toHash(next);
}

window.addEventListener("hashchange", () => {
  route.current = fromHash(window.location.hash);
});
