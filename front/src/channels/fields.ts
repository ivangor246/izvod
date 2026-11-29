export function trimChannelField(value: string) {
  return value.replace(/^\p{White_Space}+|\p{White_Space}+$/gu, '')
}
