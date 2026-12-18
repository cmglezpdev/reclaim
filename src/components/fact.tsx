import type { Fact } from "@/bindings";
import { GlyphIcon, IconTip } from "@/components/item-icon";
import { formatFact } from "@/lib/format";
import { factIcon, type Glyph } from "@/lib/icons";

type Part = { text: string; icon: Glyph | undefined };

function shown(fact: Fact) {
  const style = factIcon(fact);
  const value = formatFact(fact);
  const parts: Part[] = (style?.list ? value.split(", ") : [value]).map(
    (text) => ({ text, icon: style?.part?.(text) }),
  );
  return {
    label: style && {
      icon: style.valueIcon?.(value) ?? style.icon,
      iconOnly: style.iconOnly,
    },
    parts,
    named: parts.every((part) => part.icon),
  };
}

function Parts({ parts, oneLine }: { parts: Part[]; oneLine: boolean }) {
  const runs: ({ text: string; icon: Glyph } | string)[] = [];
  for (const part of parts) {
    const last = runs[runs.length - 1];
    if (part.icon) runs.push({ text: part.text, icon: part.icon });
    else if (typeof last === "string")
      runs[runs.length - 1] += `, ${part.text}`;
    else runs.push(part.text);
  }
  return runs.map((run, index) => {
    if (typeof run === "string") {
      return (
        <span key={index} className={oneLine ? "min-w-0 truncate" : "min-w-0"}>
          {run}
        </span>
      );
    }
    return oneLine ? (
      <IconTip key={index} icon={run.icon} label={run.text} />
    ) : (
      <span key={index} className="inline-flex items-center gap-1">
        <GlyphIcon icon={run.icon} />
        {run.text}
      </span>
    );
  });
}

export function FactLabel({ fact }: { fact: Fact }) {
  const { label } = shown(fact);
  if (!label) return fact.label;
  if (label.iconOnly) return <IconTip icon={label.icon} label={fact.label} />;
  return (
    <span className="inline-flex items-center gap-1.5">
      <GlyphIcon icon={label.icon} />
      {fact.label}
    </span>
  );
}

export function FactValue({ fact }: { fact: Fact }) {
  return (
    <span className="inline-flex flex-wrap items-center justify-end gap-x-2 gap-y-1">
      <Parts parts={shown(fact).parts} oneLine={false} />
    </span>
  );
}

export function FactInline({ fact }: { fact: Fact }) {
  const { label, parts, named } = shown(fact);
  return (
    <span className="flex min-w-0 items-center gap-1.5">
      {named ? null : label?.iconOnly ? (
        <IconTip icon={label.icon} label={fact.label} />
      ) : (
        <>
          {label && <GlyphIcon icon={label.icon} />}
          <span className="shrink-0">{fact.label}:</span>
        </>
      )}
      <Parts parts={parts} oneLine />
    </span>
  );
}
