import { useState } from "react";
import { create } from "zustand";
import { Button, Dialog, Field, Input } from "@/components/ui";

/** Questions of the app itself. The ones of the browser do not exist in the desktop window. */
interface Question { title: string; text?: string; action: string; danger?: boolean; value?: string; label?: string; answer: (v: string | null) => void }
const useAsk = create<{ q: Question | null }>(() => ({ q: null }));
const put = (q: Omit<Question, "answer">) =>
  new Promise<string | null>((resolve) => {
    useAsk.getState().q?.answer(null);
    useAsk.setState({ q: { ...q, answer: resolve } });
  });
export const askText = (title: string, value = "", label = "Name") => put({ title, value, label, action: "OK" });
export const askYes = async (title: string, text: string, action: string, danger = false) => (await put({ title, text, action, danger })) !== null;

export function Ask() {
  const { q } = useAsk();
  return q && <Form key={q.title} q={q} />;
}
function Form({ q }: { q: Question }) {
  const [value, setValue] = useState(q.value ?? "");
  const end = (v: string | null) => {
    useAsk.setState({ q: null });
    q.answer(v);
  };
  const ok = q.value === undefined || value.trim() !== "" || q.value !== "";
  return (
    <Dialog
      open
      onClose={() => end(null)}
      title={q.title}
      description={q.text}
      footer={
        <>
          <Button onClick={() => end(null)}>Cancel</Button>
          <Button variant={q.danger ? "danger" : "primary"} disabled={!ok} onClick={() => end(value)}>
            {q.action}
          </Button>
        </>
      }
    >
      {q.value !== undefined && (
        <form onSubmit={(e) => (e.preventDefault(), ok && end(value))}>
          <Field label={q.label ?? "Name"}>
            <Input autoFocus value={value} onChange={(e) => setValue(e.target.value)} onFocus={(e) => e.target.select()} />
          </Field>
        </form>
      )}
    </Dialog>
  );
}
