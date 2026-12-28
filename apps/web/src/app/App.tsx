import { getApiRuntimeConfig } from '../services/httpClient'

export function App() {
  const apiConfig = getApiRuntimeConfig()

  return (
    <main className="mx-auto flex min-h-screen max-w-3xl flex-col justify-center px-6 py-12">
      <header className="space-y-3 border-b border-slate-200 pb-6">
        <p className="text-sm font-semibold text-teal-800">
          Phase 0: Project Foundation (Web-First)
        </p>
        <h1 className="text-3xl font-bold tracking-tight text-slate-900 sm:text-4xl">
          Lavora
        </h1>
        <p className="text-base text-slate-700">
          Fondasi aplikasi web untuk sistem manajemen laundry. Fitur bisnis,
          autentikasi, dan antarmuka operasional akan dibangun pada fase
          berikutnya.
        </p>
      </header>

      <section
        aria-label="Konfigurasi fondasi web"
        className="mt-6 rounded-lg border border-slate-200 bg-white p-5"
      >
        <dl className="grid grid-cols-1 gap-4 sm:grid-cols-2">
          <div>
            <dt className="text-sm font-medium text-slate-600">Target rilis</dt>
            <dd className="mt-1 text-base font-semibold text-slate-900">
              Web Application
            </dd>
          </div>
          <div>
            <dt className="text-sm font-medium text-slate-600">
              Base path API
            </dt>
            <dd className="mt-1 font-mono text-sm text-slate-900">
              {apiConfig.baseUrl}
            </dd>
          </div>
        </dl>
      </section>
    </main>
  )
}
