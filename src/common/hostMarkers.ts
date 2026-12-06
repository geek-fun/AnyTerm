import { Cloud, CodeXml, Database, Globe, Server, Shield } from 'lucide-vue-next';

export const hostIcons = {
  server: Server,
  cloud: Cloud,
  code: CodeXml,
  database: Database,
  globe: Globe,
  shield: Shield,
};
export const hostColors = ['slate', 'blue', 'teal', 'amber', 'rose', 'violet'] as const;

export const hostIcon = (icon?: string | null) =>
  icon && Object.prototype.hasOwnProperty.call(hostIcons, icon)
    ? hostIcons[icon as keyof typeof hostIcons]
    : Server;
