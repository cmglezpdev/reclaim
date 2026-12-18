import { readFileSync, readdirSync } from "node:fs";
import { parse } from "yaml";

const DIR = ".github/workflows";

// A tag can move, so a third-party action runs only at a full commit SHA. Local ./ actions are ours.
const problems = readdirSync(DIR)
  .filter((name) => /\.ya?ml$/.test(name))
  .flatMap((name) => {
    const { jobs = {} } = parse(readFileSync(`${DIR}/${name}`, "utf8")) ?? {};
    return Object.entries(jobs)
      .flatMap(([job, { uses, steps = [] }]) => [
        ...(uses ? [[`jobs.${job}`, uses]] : []),
        ...steps.flatMap((step, index) =>
          step?.uses ? [[`jobs.${job}.steps[${index}]`, step.uses]] : [],
        ),
      ])
      .filter(([, ref]) => !ref.startsWith("./") && !/@[0-9a-f]{40}$/.test(ref))
      .map(([where, ref]) => `${DIR}/${name} ${where}: ${ref}`);
  });

if (problems.length > 0) {
  console.error(
    `Pin each action to the full commit SHA of its tag, with the version in a trailing comment.\n${problems.join("\n")}`,
  );
  process.exit(1);
}
