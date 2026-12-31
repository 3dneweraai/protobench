// A browser that a script starts goes when the script does, however that is:
// done, failed, or told to stop, as by `timeout`. One that stays behind draws
// on, and has a whole core for it.

/// Ties what was started to this process, and gives it back.
export const goesToo = (started) => {
  process.on("exit", () => started.kill());
  return started;
};

for (const [signal, number] of [["SIGHUP", 1], ["SIGINT", 2], ["SIGTERM", 15]]) {
  process.on(signal, () => process.exit(128 + number));
}
