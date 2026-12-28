import { getApiBaseUrl } from '../lib/env'
import type { ApiRuntimeConfig } from '../types/api'

export function getApiRuntimeConfig(): ApiRuntimeConfig {
  return {
    baseUrl: getApiBaseUrl(),
  }
}

export function buildApiUrl(path: string): string {
  const normalizedPath = path.startsWith('/') ? path : `/${path}`
  return `${getApiBaseUrl()}${normalizedPath}`
}
