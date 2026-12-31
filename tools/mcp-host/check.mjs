#!/usr/bin/env node
// Starts the image of this folder as `deploy/compose.yml` runs it, with the
// same limits and no Docker socket, and is a stranger to it: compiles plain C
// and sketches, sends it sources that try to read what is not theirs or to
// take all there is, and says how much memory, how many processes and how
// much of /tmp it all took.
//
//     node tools/mcp-host/check.mjs [image] [memory] [size of /tmp]
//
// It talks to nothing but the container it starts, on this computer.
import { execFileSync, spawnSync } from "node:child_process";
import { appendFileSync, readFileSync } from "node:fs";

const image = process.argv[2] ?? "protobench-mcp";
const memory = process.argv[3] ?? "1g";
const temporary = process.argv[4] ?? "64m";
const name = `protobench-mcp-check-${process.pid}`;
const PAGE = "https://protobench.3dneweraai.com";
const PUBLIC = "https://protobench-mcp.3dneweraai.com";
// Only this run knows it, and no compile is to find it.
const TOKEN = `check-${process.pid}-${Date.now()}-not-to-be-read`;
const MARK = "kept-by-another-session";

const docker = (...args) => execFileSync("docker", args, { encoding: "utf8" }).trim();
const inside = (script) => docker("exec", name, "sh", "-c", script);
// What the server said of itself, which it does not say to a caller.
const logs = () => spawnSync("docker", ["logs", "--tail", "60", name], { stdio: "inherit" });
const sketch = (file) =>
    readFileSync(new URL(`../../examples/sketches/${file}.ino`, import.meta.url), "utf8");

function check(holds, what) {
    if (!holds) throw new Error(what);
    console.log(`ok: ${what.split("\n")[0].slice(0, 110)}`);
}

docker(
    "run", "--detach", "--name", name,
    // What deploy/compose.yml gives it: a root that is only read, nothing
    // it may ask the kernel for, no socket of Docker, and these limits.
    "--read-only", "--cap-drop", "ALL", "--security-opt", "no-new-privileges",
    "--pids-limit", "256", "--memory", memory, "--memory-swap", memory, "--cpus", "1.5",
    "--tmpfs", "/sessions:rw,noexec,nosuid,nodev,size=192m,mode=0700,uid=10001,gid=10001",
    "--tmpfs", `/tmp:rw,noexec,nosuid,nodev,size=${temporary}`,
    "--publish", "127.0.0.1::8787",
    // A token, which the server there has none of: no compile is to find it.
    "--env", `PROTOBENCH_MCP_TOKEN=${TOKEN}`,
    image,
    "mcp", "--http", "0.0.0.0:8787", "--hosted", "--compiler", "here", "--root", "/sessions",
    "--page", `${PAGE}/`, "--public", PUBLIC, "--address-header", "CF-Connecting-IP",
    // Many compiles in a minute, which a stranger is not given.
    "--rate", "600",
);

let failed = false;
try {
    const at = docker("port", name, "8787/tcp").split("\n")[0];
    const base = `http://${at}`;
    const up = async () => (await fetch(`${base}/health`)).status === 200;
    for (let tries = 0; ; tries++) {
        if (await up().catch(() => false)) break;
        if (tries > 120) throw new Error("it did not start");
        await new Promise((go) => setTimeout(go, 500));
    }
    logs();
    // How much of /tmp is taken, at the most, from here on.
    docker(
        "exec", "--detach", name, "sh", "-c",
        "most=0; while :; do used=$(df -k --output=used /tmp | tail -n 1); " +
            "[ \"$used\" -gt \"$most\" ] && most=$used && echo \"$most\" > /tmp/.most; sleep 0.1; done",
    );

    const megabytes = (bytes) => Math.round(Number(bytes) / 1048576);
    const peak = () => megabytes(inside("cat /sys/fs/cgroup/memory.peak"));
    const stopped = () => Number(inside("sed -n 's/^oom_kill //p' /sys/fs/cgroup/memory.events"));
    const measures = [["Started, nobody calling", peak()]];

    let id = 0;
    async function post(session, method, params, address = "203.0.113.7") {
        const headers = {
            "Content-Type": "application/json",
            Accept: "application/json, text/event-stream",
            Authorization: `Bearer ${TOKEN}`,
            "CF-Connecting-IP": address,
        };
        if (session) headers["Mcp-Session-Id"] = session;
        const body = JSON.stringify({ jsonrpc: "2.0", id: ++id, method, params });
        const answer = await fetch(`${base}/mcp`, { method: "POST", headers, body });
        return { status: answer.status, headers: answer.headers, json: await answer.json() };
    }
    async function begin(address) {
        const hello = await post(null, "initialize", { protocolVersion: "2025-06-18" }, address);
        check(hello.status === 200, `a session begins: ${JSON.stringify(hello.json)}`);
        return hello.headers.get("mcp-session-id");
    }
    async function call(session, tool, args) {
        const began = Date.now();
        const { json } = await post(session, "tools/call", { name: tool, arguments: args });
        const content = json.result?.content ?? [];
        const text = content.filter((one) => one.type === "text").map((one) => one.text).join("\n");
        return {
            text: text || JSON.stringify(json),
            wrong: json.result?.isError === true || json.error !== undefined,
            pictures: content.filter((one) => one.type === "image").length,
            seconds: (Date.now() - began) / 1000,
        };
    }
    const lamp = (path, code) => ({
        path,
        name: "Lamp",
        parts: [{ id: "R1", kind: "resistor" }, { id: "D1", kind: "led" }],
        nets: [["D13", "R1.1"], ["R1.2", "D1.+"], ["D1.-", "GND"]],
        ...(code === undefined ? {} : { code }),
    });
    const main = "int main(void) { return 0; }\n";

    // Without the token nobody is let in, and the health is told to anybody.
    const none = await fetch(`${base}/mcp`, { method: "POST", body: "{}" });
    check(none.status === 401, "a caller with no token is refused");
    const page = await fetch(`${base}/mcp`, { method: "POST", body: "{}", headers: { Origin: "https://evil.example" } });
    check(page.status === 403, "a page that was not named is refused");

    const session = await begin();
    const tools = await post(session, "tools/list", {});
    const names = tools.json.result.tools.map((tool) => tool.name);
    check(names.includes("build") && names.includes("run"), `the tools are told: ${names}`);

    // What compiles.
    const blink = "#include <avr/io.h>\n#include <util/delay.h>\nint main(void) { DDRB = 1 << PB5; " +
        "for (;;) { PORTB ^= 1 << PB5; _delay_ms(100); } }\n";
    let built = await call(session, "build", lamp("lamp", blink));
    check(!built.wrong, `plain C compiles, in ${built.seconds} s: ${built.text.slice(0, 80)}`);
    measures.push(["Plain C compiled", peak()]);

    const servo = "#include <Servo.h>\nServo arm;\nvoid setup() { arm.attach(9); " +
        "Serial.begin(9600); }\nvoid loop() { Serial.println(millis()); }\n";
    built = await call(session, "build", lamp("arm", servo));
    check(!built.wrong, `a sketch with Servo compiles, in ${built.seconds} s: ${built.text.slice(0, 80)}`);
    measures.push(["A sketch with Servo compiled", peak()]);

    // The library that takes the most.
    const heavy = sketch("plotter-u8g2");
    built = await call(session, "build", lamp("plotter", heavy));
    check(!built.wrong, `a sketch with U8g2 compiles, in ${built.seconds} s: ${built.text.slice(0, 80)}`);
    measures.push(["A sketch with U8g2 compiled", peak()]);

    // As many at once as the server lets, each the one that takes the most.
    const other = await begin("203.0.113.8");
    const both = await Promise.all([
        call(session, "build", lamp("plotter", heavy)),
        call(other, "build", lamp("plotter", heavy)),
    ]);
    check(both.every((one) => !one.wrong), `two sketches compile at once: ${both.map((one) => one.seconds)} s`);
    measures.push(["Two sketches with U8g2 compiled at once", peak()]);
    built = await call(other, "build", lamp("lights", sketch("rainbow-fastled")));
    check(!built.wrong, `a sketch with FastLED compiles, in ${built.seconds} s: ${built.text.slice(0, 80)}`);

    const ran = await call(session, "run", { path: "lamp", steps: [{ ms: 300 }], picture: true });
    check(!ran.wrong && ran.pictures === 1, `it runs and draws a picture, in ${ran.seconds} s: ${ran.text.slice(0, 80)}`);
    measures.push(["A run with its picture", peak()]);
    check(stopped() === 0, "nothing was stopped for memory so far");

    const shown = await call(session, "show", { path: "lamp" });
    const link = shown.text.match(/https:\/\/\S+\?from=(\S+)/);
    check(link && shown.text.includes(`${PAGE}/?from=${PUBLIC}/shared/`), `show answers a link: ${shown.text}`);
    const bundle = await fetch(base + new URL(link[1].replace(/[.)]+$/, "")).pathname, { headers: { Origin: PAGE } });
    const project = await bundle.json();
    check(
        bundle.status === 200 && project.format === 1 && project.hex.includes(":00000001FF") &&
            bundle.headers.get("access-control-allow-origin") === PAGE,
        "the page may fetch what the link names",
    );

    // What another session keeps, where the server itself reads it.
    built = await call(other, "build", lamp("kept", `/* ${MARK} */\n${blink}`));
    check(!built.wrong, "another session keeps a project");
    const kept = inside(`grep -l ${MARK} /sessions/*/kept.c`);
    check(kept.startsWith("/sessions/s-"), `it is in a file of the server: ${kept}`);

    const refuses = async (what, code, said) => {
        const tried = await call(session, "build", lamp("hostile", code));
        const leaks = [MARK, TOKEN, "root:x:"].filter((secret) => tried.text.includes(secret));
        check(
            tried.wrong && said.some((one) => tried.text.includes(one)) && leaks.length === 0 && tried.seconds < 30,
            `${what} is refused, in ${tried.seconds} s\n${tried.text}`,
        );
    };
    const denied = ["Permission denied", "file not found"];
    await refuses("the file of another session, in a sketch", `#include "${kept}"\nvoid setup() {}\nvoid loop() {}\n`, denied);
    await refuses("the file of another session, in C", `#include "${kept}"\n${main}`, denied);
    await refuses("the file of another session, by the assembler", `__asm__(".incbin \\"${kept}\\"");\n${main}`, denied);
    await refuses("/etc/passwd", `#include "/etc/passwd"\n${main}`, denied);
    await refuses("the token of the server", `#include "/proc/1/environ"\n${main}`, denied);
    await refuses("/dev/zero", `#include "/dev/zero"\n${main}`, denied);
    measures.push(["Sources that read what is not theirs", peak()]);

    const bomb = "#define A(x) x x x x x x x x x x\n#define B(x) A(A(A(A(A(A(A(A(A(x)))))))))\nint a = B(1 +) 1;\n";
    const much = ["took more than"];
    await refuses("a macro that is a thousand million numbers, in C", bomb + main, much);
    await refuses("the same in a sketch", `${bomb}void setup() {}\nvoid loop() {}\n`, much);
    await refuses("a file of two thousand million bytes", `__asm__(".fill 2000000000, 1, 65");\n${main}`, much);
    measures.push(["Sources that ask for all there is", peak()]);

    // It is still there, for everybody, and nothing of a compile is left.
    check(await up(), "the server is up after all of it");
    built = await call(other, "build", lamp("lamp", blink));
    check(!built.wrong, "and still compiles");
    const left = inside("ls -A /tmp");
    check(!left.includes("protobench-compile"), `no folder of a compile is left: ${left}`);
    check(inside("ls /var/run/docker.sock 2>&1 || true").includes("No such file"), "there is no Docker socket in it");
    check(inside("command -v docker || echo none") === "none", "and no command that talks to Docker");
    check(inside("id -u") === "10001", "it runs as a user of its own");
    check(inside("touch /usr/x 2>&1 || true").includes("Read-only"), "its root is only read");

    const size = megabytes(docker("image", "inspect", image, "--format", "{{.Size}}"));
    const processes = Number(inside("cat /sys/fs/cgroup/pids.peak"));
    check(processes < 200, `it all fits in 256 processes: ${processes} at the most`);
    const filled = Number(inside("cat /tmp/.most"));
    const summary = [
        "## The bench for strangers, in one container",
        "",
        `The image is ${size} MB. It ran with ${memory} of memory, 1.5 processors, 256 processes and`,
        `${temporary} of /tmp, on a root that is only read, with no capability and no Docker socket,`,
        "and compiled in processes of its own.",
        "",
        "| After | The most memory the container had taken, MB |",
        "| --- | --- |",
        ...measures.map(([what, most]) => `| ${what} | ${most} |`),
        "",
        "That counts the files of the compilers the kernel keeps in memory, which it gives back when",
        "memory is short, and what is written in /sessions and /tmp, which are memory too.",
        "",
        `The most processes at once, threads counted: ${processes} of 256. The most of /tmp taken:`,
        `${filled} kB of ${temporary}. Stopped for memory: ${stopped()} (only compiles that asked for all`,
        "there is are).",
    ].join("\n");
    console.log(`\n${summary}`);
    if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY, `${summary}\n`);
} catch (error) {
    failed = true;
    console.error(`FAILED: ${error.message}`);
    logs();
} finally {
    docker("stop", "--time", "1", name);
    docker("container", "rm", name);
}
process.exit(failed ? 1 : 0);
