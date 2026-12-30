import { lazy, useEffect } from "react";
import { Routes, Route, useLocation } from "react-router-dom";
import { useQuery } from "@tanstack/react-query";
import { Layout } from "./components/layout/Layout";
import { api } from "./lib/api";
import { useAppStore } from "./stores/app";
import { useInitTheme } from "./lib/theme";

import ActivityHome from "@/components/activity/ActivityHome";

const InboxHome = lazy(() => import("@/components/inbox/InboxHome"));
const DashboardPage = lazy(() => import("@/components/dashboard/DashboardPage"));
const AgentsPage = lazy(() => import("@/components/agents/AgentsPage"));
const ProjectsPage = lazy(() => import("@/components/projects/ProjectsPage"));
const ProjectDetailPage = lazy(() => import("@/components/projects/ProjectDetailPage"));
const SkillsPage = lazy(() => import("@/components/skills/SkillsPage"));
const SkillDetailPage = lazy(() => import("@/components/skills/SkillDetailPage"));
const MatrixPage = lazy(() => import("@/components/skills/MatrixPage"));
const StorePage = lazy(() => import("@/components/store/StorePage"));
const PluginsPage = lazy(() => import("@/components/plugins/PluginsPage"));
const McpPage = lazy(() => import("@/components/mcp/McpPage"));
const McpDetailPage = lazy(() => import("@/components/mcp/McpDetailPage"));
const SettingsPage = lazy(() => import("@/components/settings/SettingsPage"));
const MemoriesPage = lazy(() => import("@/components/memories/MemoriesPage"));
const AgentMemoriesPage = lazy(() => import("@/components/memories/AgentMemoriesPage"));
const MemoryDetailPage = lazy(() => import("@/components/memories/MemoryDetailPage"));
const InstructionsPage = lazy(() => import("@/components/instructions/InstructionsPage"));
const ProjectInstructionsPage = lazy(() => import("@/components/instructions/ProjectInstructionsPage"));
const InstructionDetailPage = lazy(() => import("@/components/instructions/InstructionDetailPage"));
const TemplatesPage = lazy(() => import("@/components/templates/TemplatesPage"));
const TemplateDetailPage = lazy(() => import("@/components/templates/TemplateDetailPage"));
const TemplateEditorPage = lazy(() => import("@/components/templates/TemplateEditorPage"));

export default function App() {
  useInitTheme();
  const setAgents = useAppStore((s) => s.setAgents);

  const { pathname } = useLocation();
  const { data } = useQuery({
    queryKey: ["agents"],
    queryFn: api.getAgents,
    enabled: pathname !== "/",
  });

  useEffect(() => {
    if (data?.agents) setAgents(data.agents);
  }, [data, setAgents]);

  return (
    <Routes>
      <Route element={<Layout />}>
        <Route path="/" element={<ActivityHome />} />
        <Route path="/inbox" element={<InboxHome />} />
        <Route path="/library" element={<DashboardPage />} />
        <Route path="/agents" element={<AgentsPage />} />
        <Route path="/projects" element={<ProjectsPage />} />
        <Route path="/projects/:projectId" element={<ProjectDetailPage />} />
        <Route path="/skills/:skillName" element={<SkillDetailPage />} />
        <Route path="/skills" element={<SkillsPage />} />
        <Route path="/matrix" element={<MatrixPage />} />
        <Route path="/memories" element={<MemoriesPage />} />
        <Route path="/memories/agent/:agentId" element={<AgentMemoriesPage />} />
        <Route path="/memories/:memoryId" element={<MemoryDetailPage />} />
        <Route path="/instructions" element={<InstructionsPage />} />
        <Route path="/instructions/project/:projectId" element={<ProjectInstructionsPage />} />
        <Route path="/instructions/:instructionId" element={<InstructionDetailPage />} />
        <Route path="/templates" element={<TemplatesPage />} />
        <Route path="/templates/new" element={<TemplateEditorPage />} />
        <Route path="/templates/:templateId" element={<TemplateDetailPage />} />
        <Route path="/templates/:templateId/edit" element={<TemplateEditorPage />} />
        <Route path="/store" element={<StorePage />} />
        <Route path="/plugins" element={<PluginsPage />} />
        <Route path="/mcp/:serverId" element={<McpDetailPage />} />
        <Route path="/mcp" element={<McpPage />} />
        <Route path="/settings" element={<SettingsPage />} />
      </Route>
    </Routes>
  );
}
