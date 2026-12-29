import { randomBytes } from "node:crypto";
import type {
  OAuthClientProvider,
  OAuthDiscoveryState,
} from "@modelcontextprotocol/sdk/client/auth.js";
import type {
  OAuthClientInformationMixed,
  OAuthClientMetadata,
  OAuthTokens,
} from "@modelcontextprotocol/sdk/shared/auth.js";

export interface McpOAuthState {
  clientInformation?: OAuthClientInformationMixed;
  tokens?: OAuthTokens;
  codeVerifier?: string;
  discovery?: OAuthDiscoveryState;
}

export interface McpAuthEntry {
  headers?: Record<string, string>;
  env?: Record<string, string>;
  oauth?: McpOAuthState;
}

// Keep live probe credentials for this host process only. Never load or
// overwrite a legacy authorization store or expose its values to the browser.
const entries = new Map<string, McpAuthEntry>();

export async function getMcpAuthEntry(id: string): Promise<McpAuthEntry | undefined> {
  return entries.get(id);
}

export async function setMcpAuthOverrides(
  id: string,
  overrides: { headers?: Record<string, string>; env?: Record<string, string> }
): Promise<McpAuthEntry> {
  const entry = { ...overrides, oauth: entries.get(id)?.oauth };
  if (entry.oauth || entry.headers || entry.env) entries.set(id, entry);
  else entries.delete(id);
  return entry;
}

export async function clearMcpOAuth(id: string): Promise<void> {
  clearPendingOAuthUrl(id);
  for (const [state, pending] of stateToServerId) if (pending.id === id) stateToServerId.delete(state);
  const entry = entries.get(id);
  if (entry?.headers || entry?.env) delete entry.oauth;
  else entries.delete(id);
}

export async function hasMcpOAuthTokens(id: string): Promise<boolean> {
  const entry = await getMcpAuthEntry(id);
  return !!entry?.oauth?.tokens?.access_token;
}

export function oauthRedirectUrl(): string {
  const port = Number(process.env.PORT) || 3742;
  return `http://127.0.0.1:${port}/oauth/callback`;
}

const pendingAuthUrls = new Map<string, string>();
const stateToServerId = new Map<string, { id: string; expires: number }>();

export function getPendingOAuthUrl(serverId: string): string | undefined {
  return pendingAuthUrls.get(serverId);
}

export function clearPendingOAuthUrl(serverId: string): void {
  pendingAuthUrls.delete(serverId);
}

export function getServerIdForOAuthState(state: string): string | undefined {
  const pending = stateToServerId.get(state);
  stateToServerId.delete(state);
  return pending && pending.expires > Date.now() ? pending.id : undefined;
}

export class McpOAuthProvider implements OAuthClientProvider {
  constructor(
    private readonly serverId: string,
    private readonly redirect: string
  ) {}

  get redirectUrl(): string {
    return this.redirect;
  }

  get clientMetadata(): OAuthClientMetadata {
    return {
      redirect_uris: [this.redirect],
      client_name: "AgentBase",
      token_endpoint_auth_method: "none",
    };
  }

  private async entry(): Promise<McpAuthEntry | undefined> {
    return getMcpAuthEntry(this.serverId);
  }

  private async updateOAuth(
    mutate: (oauth: McpOAuthState) => void
  ): Promise<void> {
    const entry = entries.get(this.serverId) ?? {};
    const oauth = entry.oauth ?? {};
    mutate(oauth);
    entry.oauth = oauth;
    entries.set(this.serverId, entry);
  }

  async state(): Promise<string> {
    const state = randomBytes(16).toString("hex");
    if (stateToServerId.size >= 128) stateToServerId.delete(stateToServerId.keys().next().value!);
    stateToServerId.set(state, { id: this.serverId, expires: Date.now() + 5 * 60_000 });
    return state;
  }

  async clientInformation(): Promise<OAuthClientInformationMixed | undefined> {
    const info = (await this.entry())?.oauth?.clientInformation;
    if (!info) return undefined;
    // Dynamic registrations must use the current loopback redirect.
    const redirects = Array.isArray((info as OAuthClientInformationMixed & { redirect_uris?: unknown }).redirect_uris)
      ? (info as { redirect_uris: unknown[] }).redirect_uris.map(String)
      : [];
    if (!redirects.includes(this.redirect)) return undefined;
    return info;
  }

  async saveClientInformation(info: OAuthClientInformationMixed): Promise<void> {
    await this.updateOAuth((oauth) => {
      oauth.clientInformation = info;
    });
  }

  async tokens(): Promise<OAuthTokens | undefined> {
    return (await this.entry())?.oauth?.tokens;
  }

  async saveTokens(tokens: OAuthTokens): Promise<void> {
    await this.updateOAuth((oauth) => {
      oauth.tokens = tokens;
    });
  }

  async redirectToAuthorization(url: URL): Promise<void> {
    if (!["http:", "https:"].includes(url.protocol) || url.username || url.password) throw new Error("Unsupported authorization URL");
    pendingAuthUrls.set(this.serverId, url.toString());
  }

  async saveCodeVerifier(codeVerifier: string): Promise<void> {
    await this.updateOAuth((oauth) => {
      oauth.codeVerifier = codeVerifier;
    });
  }

  async codeVerifier(): Promise<string> {
    return (await this.entry())?.oauth?.codeVerifier ?? "";
  }

  async discoveryState(): Promise<OAuthDiscoveryState | undefined> {
    return (await this.entry())?.oauth?.discovery;
  }

  async saveDiscoveryState(state: OAuthDiscoveryState): Promise<void> {
    await this.updateOAuth((oauth) => {
      oauth.discovery = state;
    });
  }
}

export function createOAuthProvider(serverId: string): McpOAuthProvider {
  return new McpOAuthProvider(serverId, oauthRedirectUrl());
}
