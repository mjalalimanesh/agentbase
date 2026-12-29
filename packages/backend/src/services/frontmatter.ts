import matter from "gray-matter";

// gray-matter ships a JavaScript evaluator. Its stringify helper also parses
// string input, so apply the same restriction when saving templates.
const dataOnly = {
  engines: {
    javascript: () => { throw new Error("Executable frontmatter is unsupported"); },
  },
};

export function readFrontmatter(raw: string) {
  return matter(raw, dataOnly);
}

export function writeFrontmatter(content: string, data: Record<string, string>) {
  return matter.stringify(content, data, dataOnly);
}
