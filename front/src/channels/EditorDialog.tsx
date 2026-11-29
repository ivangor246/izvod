import { useLayoutEffect, useRef, type ReactNode } from 'react'

interface Props {
  title: string
  busy: boolean
  onClose: () => void
  children: ReactNode
}

export function EditorDialog({ title, busy, onClose, children }: Props) {
  const dialog = useRef<HTMLDialogElement>(null)
  useLayoutEffect(() => {
    const element = dialog.current!
    const opener = document.activeElement
    element.showModal()
    return () => {
      element.close()
      if (opener instanceof HTMLElement) opener.focus()
    }
  }, [])

  return (
    <dialog ref={dialog} className="channel-editor" aria-labelledby="editor-title"
      onCancel={event => { event.preventDefault(); if (!busy) onClose() }}>
      <h2 id="editor-title">{title}</h2>
      {children}
    </dialog>
  )
}
