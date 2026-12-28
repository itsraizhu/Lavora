export const DEFAULT_API_BASE_URL = '/api/v1'

export function getApiBaseUrl(): string {
  const configured = import.meta.env.VITE_API_BASE_URL?.trim()
  if (!configured) {
    return DEFAULT_API_BASE_URL
  }
  return configured.replace(/\/+$/, '')
}
