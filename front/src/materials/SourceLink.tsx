export function SourceLink({ url }: { url: string }) {
  if (!/^https?:\/\//i.test(url)) return <span>{url}</span>
  return <a className="channel-link" href={url} target="_blank" rel="noreferrer">{url}</a>
}
