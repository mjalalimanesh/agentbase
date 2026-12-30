import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { BrowserRouter } from "react-router-dom";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import App from "./App";
import { initTheme } from "@/lib/theme";
import { getAuthToken, initAuth } from "@/lib/api";
import { Button } from "@/components/ui/button";
import "./styles/index.css";

const queryClient = new QueryClient({
  defaultOptions: {
    queries: {
      staleTime: 30_000,
      refetchOnWindowFocus: false,
    },
  },
});

initTheme();
const root = createRoot(document.getElementById("root")!);

async function bootstrap() {
  root.render(<main className="min-h-screen grid place-items-center p-6 text-ink-muted text-sm">
    <p role="status">Connecting to AgentBase…</p>
  </main>);
  await initAuth();
  if (!getAuthToken()) {
    root.render(<main className="min-h-screen grid place-items-center p-6">
      <section role="alert" className="space-y-4 max-w-md">
        <h1 className="text-xl font-semibold">Couldn’t connect to AgentBase</h1>
        <p className="text-sm text-ink-muted leading-relaxed">
          Check that the local server is running. Open its address on this machine in a browser that sends
          Fetch Metadata headers. Access through other sites is disabled.
        </p>
        <Button variant="secondary" onClick={() => void bootstrap()}>Try again</Button>
      </section>
    </main>);
    return;
  }

  root.render(
    <StrictMode>
      <QueryClientProvider client={queryClient}>
        <BrowserRouter>
          <App />
        </BrowserRouter>
      </QueryClientProvider>
    </StrictMode>
  );
}

void bootstrap();
