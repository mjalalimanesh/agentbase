import type { FastifyInstance } from "fastify";

export default async function authRoutes(app: FastifyInstance, { credential }: { credential: string }) {
  // Fetch Metadata restricts this route in browsers. Local native clients can
  // set their own headers. The service assumes a single trusted local user.
  app.get("/api/auth/token", async (request, reply) => {
    if (request.headers["sec-fetch-site"] !== "same-origin"
      || request.headers["x-agentbase-client"] !== "browser") {
      return reply.code(403).send({ error: "Open AgentBase on its local origin" });
    }
    return { token: credential };
  });
}
