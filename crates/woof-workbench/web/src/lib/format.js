export function shortActor(id) {
  return id?.includes(':') ? id.split(':')[1] : id || '';
}

export function stateBadgeClass(summary) {
  if (summary === 'affirmed') return 'revision';
  if (summary === 'denied' || summary === 'conflicting') return 'objection';
  if (summary === 'undetermined') return 'warn';
  return '';
}

export function stateLabel(summary) {
  switch (summary) {
    case 'affirmed':
      return 'Holds';
    case 'denied':
      return 'Fails';
    case 'undetermined':
      return 'Unknown';
    case 'outside_scope':
      return 'Out of scope';
    case 'conflicting':
      return 'Disputed';
    case 'unassessed':
      return 'Unchecked';
    default:
      return summary;
  }
}
