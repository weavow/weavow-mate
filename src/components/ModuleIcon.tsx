import {
  Braces,
  Database,
  FolderSync,
  Layers,
  Radio,
  SearchCode,
  Terminal,
  Wrench,
  type LucideProps,
} from "lucide-react";
import type { ConnectionKind, ModuleId } from "@/lib/ipc/types";

interface ModuleIconProps extends LucideProps {
  module: ModuleId;
}

/** 六大工具模块统一图标映射。 */
export function ModuleIcon({ module, ...props }: ModuleIconProps) {
  switch (module) {
    case "JSON":
      return <Braces {...props} />;
    case "SSH":
      return <Terminal {...props} />;
    case "SFTP":
      return <FolderSync {...props} />;
    case "DATABASE":
      return <Database {...props} />;
    case "REDIS":
      return <Layers {...props} />;
    case "ELASTICSEARCH":
      return <SearchCode {...props} />;
    case "KAFKA":
      return <Radio {...props} />;
    case "DEVTOOLS":
      return <Wrench {...props} />;
  }
}

/** 连接协议类型图标映射。 */
export function ConnectionKindIcon({
  kind,
  ...props
}: LucideProps & { kind: ConnectionKind }) {
  switch (kind) {
    case "SSH":
      return <Terminal {...props} />;
    case "MYSQL":
    case "POSTGRESQL":
      return <Database {...props} />;
    case "REDIS":
      return <Layers {...props} />;
    case "ELASTICSEARCH":
      return <SearchCode {...props} />;
    case "KAFKA":
      return <Radio {...props} />;
  }
}
