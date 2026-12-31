import fs from "node:fs";
import { pathToFileURL } from "node:url";

const aliases = new Map([["R02",32],["R03",33],["R04",34],["R06",35],["R07B",36],["R07D",37],["R08",38]]);
const idPattern = /^(?:NCK-)?(R0[23468]|R07[BD])$|^(C\d{2}|B\d{2}-[A-Z]\d*|M\d{2}|G\d{2}|X\d{2}(?:-GATE)?|NCK-\d{2,3}|ROUTES|PARITY|PORT-GATE|UI-END)$/;

export function normalize(value) {
  const m = idPattern.exec(value);
  return m && m[0] === value ? m[1] || m[2] : null;
}

export function parseRegister(text) {
  const result = new Map();
  for (const line of text.split(/\r?\n/)) {
    const m = /^\| \[([A-Z][A-Z0-9-]+)\]\((?:tasks\/)?[^/)]+\.md#[^)]+\) \| .* \| .* \| (Ready · published|Available · not claimed|Blocked · prerequisites|In progress · assigned|Done · accepted) \|$/.exec(line);
    if (m) result.set(m[1], m[2]);
    const accepted = /^\| \[(NCK-\d{2,3})\]\(TASKS-COMPLETED\.md#[^)]+\) \| .* \| Done in recorded scope \|$/.exec(line);
    if (accepted) result.set(accepted[1], "Done · accepted");
  }
  return result;
}

export function bodyId(body = "") {
  const values = [...body.matchAll(/^### Task ID( \/ roadmap block)?\r?\n(?:\r?\n)?([^\r\n]+)\r?$/gm)];
  if (values.length !== 1) return null;
  const [, legacy, value] = values[0];
  return normalize(legacy ? value.split(" / ", 1)[0] : value);
}

function taskId(issue) {
  if (issue.pull_request) return null;
  for (const [id, number] of aliases) if (issue.number === number) return id;
  return bodyId(issue.body || "");
}

function isHuman(user) {
  return user?.type === "User" && !user.login?.endsWith("[bot]");
}

export function decide(eventName, event, live, issues, register) {
  if (!isHuman(event.sender) || !live || live.pull_request || event.issue?.pull_request) return null;
  const id = taskId(live);
  if (eventName === "issues") {
    if (event.action !== "opened" || !id || !register.has(id)) return null;
  } else if (eventName === "issue_comment") {
    if (event.action !== "created" || !isHuman(event.comment?.user)) return null;
    const match = /^CLAIM ([A-Z0-9-]+)$/.exec(event.comment?.body || "");
    if (!match || match[0] !== event.comment?.body) return null;
    const requested = normalize(match[1]);
    if (!id || !requested || requested !== id) return "Claim warning: the exact task ID does not match the registered task on this issue. Check tasks/TASKS.md.";
  } else return null;

  const matching = [live, ...issues].filter(i => taskId(i) === id && isHuman(i.user));
  const triaged = matching.filter(i => i.labels?.some(l => ["status: ready", "status: in progress", "status: done"].includes(typeof l === "string" ? l : l.name)) || (i.assignees || []).length || i.assignee);
  const open = matching.filter(i => i.state === "open");
  const eligible = triaged.length ? triaged : open.length ? open : matching;
  const canonical = aliases.get(id) ?? eligible.reduce((min, i) => Math.min(min, i.number), Infinity);
  if (Number.isFinite(canonical) && live.number !== canonical) return `Duplicate task warning: use canonical issue #${canonical}. Do not claim or start work here; a maintainer will resolve the duplicate.`;
  if (eventName === "issues") {
    if (register.get(id) === "Done · accepted") return "Claim warning: this task is already completed in the historical register. Do not start duplicate work.";
    if (register.get(id) === "Blocked · prerequisites") return "Claim warning: this task is blocked by prerequisites. Do not start work or request assignment until the maintainer confirms eligibility.";
    return null;
  }
  const labels = new Set(live.labels.map(l => typeof l === "string" ? l : l.name));
  if (live.state === "closed" || labels.has("status: done") || register.get(id) === "Done · accepted") return "Claim warning: this task is closed or done. Do not begin work.";
  if (labels.has("status: in progress") || (live.assignees || []).length || live.assignee) return "Claim warning: this task is already claimed. Do not begin duplicate work; consult the maintainer.";
  if (!labels.has("status: ready") || !["Ready · published","Available · not claimed"].includes(register.get(id))) return "Claim warning: this task is not Ready. Wait for prerequisite verification and maintainer triage; do not begin work.";
  return "Claim request pending maintainer confirmation. This is not an assignment. Do not begin work until the maintainer confirms the owner, branch and date.";
}

async function run() {
  const event = JSON.parse(fs.readFileSync(process.env.GITHUB_EVENT_PATH, "utf8"));
  const name = process.env.GITHUB_EVENT_NAME;
  if (!event.issue || event.issue.pull_request || !isHuman(event.sender)) return;
  if (name === "issue_comment" && (event.action !== "created" || !/^CLAIM [A-Z0-9-]+$(?![\s\S])/.test(event.comment?.body || "") || !isHuman(event.comment?.user))) return;
  if (name === "issues" && (event.action !== "opened" || !bodyId(event.issue.body || ""))) return;
  if (!["issues","issue_comment"].includes(name)) return;
  const repo = process.env.GITHUB_REPOSITORY;
  const issueNumber = event.issue.number;
  if (!/^[\w.-]+\/[\w.-]+$/.test(repo) || !Number.isSafeInteger(issueNumber) || issueNumber < 1) throw Error("Invalid repository event");
  const api = "https://api.github.com/repos/" + repo;
  const request = async (path, method = "GET", body) => {
    const response = await fetch(api + path, { method, headers: { Authorization: "Bearer " + process.env.GITHUB_TOKEN, Accept: "application/vnd.github+json", "X-GitHub-Api-Version": "2022-11-28", "User-Agent": "NCK-task-claims", "Content-Type": "application/json" }, body: body === undefined ? undefined : JSON.stringify(body), redirect: "error" });
    if (!response.ok) throw Error("GitHub issue request failed: HTTP " + response.status);
    return response.json();
  };
  const live = await request("/issues/" + issueNumber);
  const register = parseRegister(fs.readFileSync("tasks/TASKS.md", "utf8"));
  if (!register.size) throw Error("Task register is unavailable");
  const id = taskId(live);
  const candidates = [];
  if (id && register.has(id) && !aliases.has(id)) {
    let complete = false;
    for (let page = 1; page <= 100; page++) {
      const batch = await request("/issues?state=all&sort=created&direction=asc&per_page=100&page=" + page);
      candidates.push(...batch);
      if (batch.length < 100) { complete = true; break; }
    }
    if (!complete) throw Error("Issue inventory exceeded verification limit; maintainer must check manually");
  }
  const refreshed = await request("/issues/" + issueNumber);
  const message = decide(name, event, refreshed, candidates, register);
  if (message) await request("/issues/" + issueNumber + "/comments", "POST", { body: message });
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  run().catch(error => {
    console.error(error.message);
    process.exitCode = 1;
  });
}
