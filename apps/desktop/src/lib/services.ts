import type {
  ListeningPort,
  ManagedService,
  ServiceExit,
} from "./types";

export interface ServicePort {
  address: string;
  port: number;
}

export function portsForService(
  ports: ListeningPort[],
  service: Pick<ManagedService, "pid" | "workspaceId" | "script">
): ListeningPort[] {
  return ports.filter(
    (port) =>
      port.pid === service.pid ||
      (port.workspaceId === service.workspaceId &&
        port.script === service.script)
  );
}

export function uniqueServicePorts(ports: ListeningPort[]): ServicePort[] {
  const byPort = new Map<number, string>();
  for (const port of ports) {
    const existing = byPort.get(port.port);
    const preferred =
      port.address === "127.0.0.1" ||
      port.address === "::1" ||
      port.address === "localhost";
    if (existing === undefined || preferred) {
      byPort.set(port.port, port.address);
    }
  }
  return Array.from(byPort, ([port, address]) => ({ address, port })).sort(
    (left, right) => left.port - right.port
  );
}

export function exitDetail(exit: ServiceExit): string {
  if (exit.success) {
    return "exited 0";
  }
  if (exit.code !== null) {
    return `exit code ${exit.code}`;
  }
  if (exit.signal !== null) {
    return `signal ${exit.signal}`;
  }
  return "failed";
}

export function portOpenLabel(port: ServicePort): string {
  return port.address === "::1" || port.address === "::"
    ? `http://[${port.address}]:${port.port}/`
    : `http://${port.address}:${port.port}/`;
}
