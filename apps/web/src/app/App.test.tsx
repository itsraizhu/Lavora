import { render, screen } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import { App } from './App'

describe('App foundation shell', () => {
  it('renders the Lavora heading and configured API base path', () => {
    render(<App />)

    expect(
      screen.getByRole('heading', { level: 1, name: 'Lavora' }),
    ).toBeInTheDocument()
    expect(screen.getByText('/api/v1')).toBeInTheDocument()
  })
})
