import { useMemo, useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Button, Dialog, DialogActions, DialogBody, DialogContent, DialogSurface, DialogTitle, Field, Input, Select, Spinner, Switch, Textarea } from '@fluentui/react-components';
import { Add24Regular, ArrowSync24Regular, Attach24Regular, ChevronLeft24Regular, ChevronRight24Regular, Delete24Regular, Mail24Regular, MailUnread24Regular, Search24Regular, Settings24Regular, Star24Regular, WeatherMoon24Regular, WeatherSunny24Regular } from '@fluentui/react-icons';
import DOMPurify from 'dompurify';
import { api, accountInputSchema, downloadAttachment, isDesktop, providerSettings, type AccountInput, type Filter, type Message } from './lib/api';
import { useUiStore } from './lib/uiStore';

type View = 'all' | 'unread' | 'flagged' | 'attachments';
const dateLabel = (value: string) => value ? new Date(value).toLocaleString(undefined, { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' }) : '';
const errorText = (error: unknown) => error instanceof Error ? error.message : String(error);

function AddAccount({ open, close, added }: { open: boolean; close: () => void; added: (id: string) => void }) {
  const [value, setValue] = useState<AccountInput>({email:'',name:'',host:'',port:993,encryption:'tls',password:''});
  const [error, setError] = useState('');
  const mutation = useMutation({ mutationFn: api.addAccount, onSuccess: account => { setError(''); close(); added(account.id); }, onError: e => setError(errorText(e)) });
  const update = (patch: Partial<AccountInput>) => setValue(current => ({...current,...patch}));
  const emailChanged = (email: string) => { const settings = providerSettings(email); update({ email, ...(settings ?? {}) }); };
  const submit = () => { const parsed = accountInputSchema.safeParse(value); if (!parsed.success) { setError('Check the email, server, port and password.'); return; } mutation.mutate(parsed.data); };
  return <Dialog open={open} onOpenChange={(_, data) => { if (!data.open) close(); }}><DialogSurface><DialogBody>
    <DialogTitle>Add an account</DialogTitle><DialogContent className="form-grid">
      <p className="muted">Connect an IMAP mailbox. Some providers require an app password. OAuth sign-in is not yet available.</p>
      <Field label="Email address" required><Input value={value.email} onChange={(_, d) => emailChanged(d.value)} type="email" /></Field>
      <Field label="Display name" required><Input value={value.name} onChange={(_, d) => update({name:d.value})} /></Field>
      <Field label="Password or app password" required><Input value={value.password} onChange={(_, d) => update({password:d.value})} type="password" /></Field>
      <div className="form-row"><Field label="IMAP server" required><Input value={value.host} onChange={(_, d) => update({host:d.value})} /></Field><Field label="Port" required><Input type="number" value={String(value.port)} onChange={(_, d) => update({port:Number(d.value)})} /></Field></div>
      <Field label="Encryption"><Select value={value.encryption} onChange={e => update({encryption:e.target.value as AccountInput['encryption']})}><option value="tls">SSL/TLS</option><option value="starttls">STARTTLS</option></Select></Field>
      {error && <p className="error" role="alert">{error}</p>}
    </DialogContent><DialogActions><Button onClick={close}>Cancel</Button><Button appearance="primary" disabled={mutation.isPending} onClick={submit}>{mutation.isPending ? 'Checking connection…' : 'Connect account'}</Button></DialogActions>
  </DialogBody></DialogSurface></Dialog>;
}

export default function App({ dark, toggleTheme }: { dark: boolean; toggleTheme: () => void }) {
  const queryClient=useQueryClient();
  const [view,setView]=useState<View>('all'); const [accountId,setAccountId]=useState<string>();
  const [search,setSearch]=useState(''); const [selected,setSelected]=useState<number>(); const [addOpen,setAddOpen]=useState(false);
  const [deleteId,setDeleteId]=useState<string>(); const [reconnectId,setReconnectId]=useState<string>(); const [reconnectPassword,setReconnectPassword]=useState(''); const [purge,setPurge]=useState(false); const [headers,setHeaders]=useState(false);
  const leftOpen=useUiStore(s=>s.leftOpen); const setLeftOpen=useUiStore(s=>s.setLeftOpen);
  const rightOpen=useUiStore(s=>s.rightOpen); const setRightOpen=useUiStore(s=>s.setRightOpen);
  const [offset,setOffset]=useState(0);
  const accounts=useQuery({queryKey:['accounts'],queryFn:api.accounts,enabled:isDesktop});
  const filter:Filter=useMemo(() => ({accountId,unreadOnly:view==='unread',attachmentsOnly:view==='attachments',flaggedOnly:view==='flagged',query:search,limit:50,offset}),[accountId,view,search,offset]);
  const messages=useQuery({queryKey:['messages',filter],queryFn:()=>api.messages(filter),enabled:isDesktop});
  const detail=useQuery({queryKey:['detail',selected],queryFn:()=>api.messageDetail(selected!),enabled:isDesktop && !!selected});
  const refresh=async()=>{ await Promise.all([queryClient.invalidateQueries({queryKey:['accounts']}),queryClient.invalidateQueries({queryKey:['messages']})]); };
  const sync=useMutation({mutationFn:async(id:string)=>api.syncAccount(id),onSuccess:refresh});
  const remove=useMutation({mutationFn:async()=>api.deleteAccount(deleteId!,purge),onSuccess:()=>{setDeleteId(undefined);setSelected(undefined);refresh();}});
  const reconnect=useMutation({mutationFn:async()=>api.reconnectAccount(reconnectId!,reconnectPassword),onSuccess:()=>{const id=reconnectId!;setReconnectId(undefined);setReconnectPassword('');refresh();sync.mutate(id);}});
  const attachment=useMutation({mutationFn:async(index:number)=>api.attachment(selected!,index),onSuccess:([filename,mime,encoded])=>downloadAttachment(filename,mime,encoded)});
  const flagUpdate=useMutation({mutationFn:async(args:{flag:'seen'|'flagged';enabled:boolean})=>api.setMessageFlag(selected!,args.flag,args.enabled),onSuccess:()=>{refresh();queryClient.invalidateQueries({queryKey:['detail',selected]});}});
  const chooseView=(next:View)=>{setView(next);setAccountId(undefined);setOffset(0);setSelected(undefined);};
  const chooseAccount=(id:string)=>{setView('all');setAccountId(id);setOffset(0);setSelected(undefined);};
  const unreadTotal=accounts.data?.reduce((sum,a)=>sum+a.unread,0) ?? 0;
  const items=messages.data ?? [];
  const selectRelative=(step:number)=>{const index=items.findIndex(m=>m.id===selected);const next=items[index+step];if(next)setSelected(next.id);};
  const safeHtml=detail.data?.html ? DOMPurify.sanitize(detail.data.html,{USE_PROFILES:{html:true},FORBID_TAGS:['img','video','audio','iframe','form','script','svg','object','embed'],FORBID_ATTR:['srcset','style']}) : '';
  const documentHtml=`<!doctype html><meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; img-src data:; form-action 'none'; base-uri 'none'"><style>body{font:14px/1.6 Segoe UI, sans-serif;color:#243044;padding:8px}a{color:#2767ad}</style>${safeHtml}`;

  return <div className="app-shell">
    <div className="titlebar"><span className="brand-mark">✦</span><strong>MailSpace</strong><span className="tagline">All your inboxes. One beautiful workspace.</span><div className="title-actions"><Button icon={dark?<WeatherSunny24Regular/>:<WeatherMoon24Regular/>} appearance="subtle" aria-label="Toggle theme" onClick={toggleTheme}/></div></div>
    <div className="workspace">
      {leftOpen && <aside className="sidebar">
        <div className="sidebar-head"><span>WORKSPACE</span><Button appearance="subtle" icon={<ChevronLeft24Regular/>} aria-label="Hide navigation" onClick={()=>setLeftOpen(false)}/></div>
        <Button className="add-button" appearance="primary" icon={<Add24Regular/>} onClick={()=>setAddOpen(true)} disabled={!isDesktop}>Add account</Button>
        <nav aria-label="Mail views" className="nav-group">
          <button className={`nav-item ${view==='all'&&!accountId?'active':''}`} onClick={()=>chooseView('all')}><Mail24Regular/>All inboxes<span className="count">{unreadTotal||''}</span></button>
          <button className={`nav-item ${view==='unread'?'active':''}`} onClick={()=>chooseView('unread')}><MailUnread24Regular/>Unread</button>
          <button className={`nav-item ${view==='flagged'?'active':''}`} onClick={()=>chooseView('flagged')}><Star24Regular/>Flagged</button>
          <button className={`nav-item ${view==='attachments'?'active':''}`} onClick={()=>chooseView('attachments')}><Attach24Regular/>Attachments</button>
        </nav>
        <div className="section-label">ACCOUNTS <span>{accounts.data?.length??0}</span></div>
        <div className="accounts">{accounts.data?.map(a=><div key={a.id} className={`account-item ${accountId===a.id?'active':''}`}>
          <button className="account-select" onClick={()=>chooseAccount(a.id)}><span className="account-avatar">{a.email.slice(0,1).toUpperCase()}</span><span className="account-copy"><strong>{a.name}</strong><small>{a.email}</small></span><span className={`status-dot ${a.status}`}/></button>
          <div className="account-actions"><Button size="small" appearance="subtle" icon={<ArrowSync24Regular/>} aria-label={a.enabled?`Sync ${a.email}`:`Reconnect ${a.email}`} onClick={()=>a.enabled?sync.mutate(a.id):setReconnectId(a.id)} disabled={sync.isPending}/><Button size="small" appearance="subtle" icon={<Delete24Regular/>} aria-label={`Remove ${a.email}`} onClick={()=>setDeleteId(a.id)}/></div>
        </div>)}</div>
        <div className="sidebar-footer"><Settings24Regular/> Settings <span className="soon">Coming later</span></div>
      </aside>}
      <section className="list-panel">
        <div className="list-head"><div className="heading-line">{!leftOpen&&<Button appearance="subtle" icon={<ChevronRight24Regular/>} aria-label="Show navigation" onClick={()=>setLeftOpen(true)}/>}<div><div className="eyebrow">YOUR MAIL</div><h1>{accountId ? accounts.data?.find(a=>a.id===accountId)?.name : view==='all'?'All inboxes':view[0].toUpperCase()+view.slice(1)}</h1></div></div><Button appearance="subtle" icon={<ArrowSync24Regular/>} aria-label="Sync all accounts" onClick={()=>accounts.data?.filter(a=>a.enabled).forEach(a=>sync.mutate(a.id))} disabled={!accounts.data?.length||sync.isPending}/></div>
        <div className="search-box"><Search24Regular/><Input appearance="underline" placeholder="Search sender or subject" value={search} onChange={(_,d)=>{setSearch(d.value);setOffset(0)}} aria-label="Search mail"/></div>
        {!isDesktop && <div className="notice">Open MailSpace as a desktop app to connect and read IMAP accounts.</div>}
        {sync.isError&&<div className="notice error" role="alert">{errorText(sync.error)}</div>}
        {messages.isError&&<div className="notice error" role="alert">{errorText(messages.error)}</div>}
        <div className="message-list">{messages.isLoading&&isDesktop?<div className="centered"><Spinner label="Loading mail"/></div>:items.length?items.map((m:Message)=><button key={m.id} className={`message-row ${selected===m.id?'selected':''} ${!m.isRead?'unread':''}`} onClick={()=>{setSelected(m.id);setRightOpen(true);}}>
          <span className="sender-avatar">{m.sender.slice(0,1).toUpperCase()||'@'}</span><span className="message-main"><span className="message-top"><strong>{m.sender||'Unknown sender'}</strong><time>{dateLabel(m.date)}</time></span><span className="subject-line">{m.subject||'(no subject)'}</span><span className="snippet-line">{m.snippet||m.accountEmail}</span></span><span className="message-badges">{m.hasAttachments&&<Attach24Regular/>}{m.flagged&&<Star24Regular/>}{!m.isRead&&<i/>}</span>
        </button>):<div className="empty-state"><div className="empty-icon"><Mail24Regular/></div><h2>{accounts.data?.length?'No messages found':'Your inboxes, together'}</h2><p>{accounts.data?.length?'Try another search or sync an account.':'Connect your first email account to see everything in one place.'}</p>{isDesktop&&!accounts.data?.length&&<Button appearance="primary" onClick={()=>setAddOpen(true)}>Add account</Button>}</div>}</div>
        <div className="list-footer"><span>{items.length ? `${offset+1}–${offset+items.length} messages` : 'No messages'}</span><div><Button size="small" disabled={offset===0} onClick={()=>setOffset(Math.max(0,offset-50))}>Previous</Button><Button size="small" disabled={items.length<50} onClick={()=>setOffset(offset+50)}>Next</Button></div></div>
      </section>
      {rightOpen&&<main className="reader-panel">{selected ? <>{detail.isLoading?<div className="centered"><Spinner label="Loading message"/></div>:detail.isError?<div className="notice error" role="alert">{errorText(detail.error)}</div>:detail.data&&<>
        <div className="reader-toolbar"><span>MESSAGE</span><div><Button appearance="subtle" icon={<ChevronLeft24Regular/>} aria-label="Previous message" onClick={()=>selectRelative(-1)}/><Button appearance="subtle" icon={<ChevronRight24Regular/>} aria-label="Next message" onClick={()=>selectRelative(1)}/><Button appearance="subtle" icon={<ChevronRight24Regular/>} aria-label="Hide reader" onClick={()=>setRightOpen(false)}/></div></div>
        <div className="reader-content"><h2>{detail.data.summary.subject||'(no subject)'}</h2><div className="sender-card"><span className="sender-avatar large">{detail.data.from.slice(0,1).toUpperCase()}</span><div><strong>{detail.data.from}</strong><small>To: {detail.data.to}</small></div><time>{dateLabel(detail.data.summary.date)}</time></div>
          <div className="reader-quick-actions"><Button size="small" appearance="subtle" disabled={flagUpdate.isPending||!accounts.data?.find(a=>a.id===detail.data?.summary.accountId)?.enabled} onClick={()=>flagUpdate.mutate({flag:'seen',enabled:!detail.data!.summary.isRead})}>{detail.data.summary.isRead?'Mark unread':'Mark read'}</Button><Button size="small" appearance="subtle" icon={<Star24Regular/>} disabled={flagUpdate.isPending||!accounts.data?.find(a=>a.id===detail.data?.summary.accountId)?.enabled} onClick={()=>flagUpdate.mutate({flag:'flagged',enabled:!detail.data!.summary.flagged})}>{detail.data.summary.flagged?'Unflag':'Flag'}</Button></div>
          {flagUpdate.isError&&<p className="error" role="alert">{errorText(flagUpdate.error)}</p>}
          {detail.data.html?<iframe title="Sanitized email body" sandbox="" referrerPolicy="no-referrer" srcDoc={documentHtml} className="email-frame"/>:<div className="plain-body">{detail.data.text||'This message has no readable text body.'}</div>}
          {!!detail.data.attachments.length&&<div className="attachments"><h3>Attachments ({detail.data.attachments.length})</h3>{detail.data.attachments.map(file=><button key={file.index} onClick={()=>attachment.mutate(file.index)} disabled={attachment.isPending}><Attach24Regular/><span>{file.filename}<small>{Math.round(file.size/1024)} KB</small></span><span>Download</span></button>)}</div>}
          <Button appearance="subtle" onClick={()=>setHeaders(!headers)}>{headers?'Hide':'Show'} technical headers</Button>{headers&&<pre className="headers">{detail.data.headers}</pre>}
        </div></>}</>:<div className="reader-empty"><div className="reader-art"><Mail24Regular/></div><h2>Nothing selected</h2><p>Choose an email to read it here.</p><Button appearance="subtle" onClick={()=>setRightOpen(false)}>Hide reading pane</Button></div>}</main>}
      {!rightOpen&&<button className="show-reader" onClick={()=>setRightOpen(true)} aria-label="Show reading pane"><ChevronLeft24Regular/></button>}
    </div>
    <AddAccount open={addOpen} close={()=>setAddOpen(false)} added={id=>{refresh();sync.mutate(id);}}/>
    <Dialog open={!!deleteId} onOpenChange={(_,d)=>{if(!d.open)setDeleteId(undefined)}}><DialogSurface><DialogBody><DialogTitle>{purge?'Delete account?':'Disconnect account?'}</DialogTitle><DialogContent><p>{purge?'The account and its local messages will be deleted.':'The connection and saved credential will be removed. Cached message listings remain available.'}</p><Switch checked={purge} onChange={(_,d)=>setPurge(d.checked)} label="Also delete locally saved mail"/>{remove.isError&&<p className="error">{errorText(remove.error)}</p>}</DialogContent><DialogActions><Button onClick={()=>setDeleteId(undefined)}>Cancel</Button><Button appearance="primary" onClick={()=>remove.mutate()} disabled={remove.isPending}>{purge?'Delete':'Disconnect'}</Button></DialogActions></DialogBody></DialogSurface></Dialog>
    <Dialog open={!!reconnectId} onOpenChange={(_,d)=>{if(!d.open)setReconnectId(undefined)}}><DialogSurface><DialogBody><DialogTitle>Reconnect account</DialogTitle><DialogContent className="form-grid"><p className="muted">Enter the password or app password for this mailbox.</p><Field label="Password" required><Input type="password" value={reconnectPassword} onChange={(_,d)=>setReconnectPassword(d.value)}/></Field>{reconnect.isError&&<p className="error" role="alert">{errorText(reconnect.error)}</p>}</DialogContent><DialogActions><Button onClick={()=>setReconnectId(undefined)}>Cancel</Button><Button appearance="primary" disabled={reconnect.isPending||!reconnectPassword} onClick={()=>reconnect.mutate()}>Reconnect</Button></DialogActions></DialogBody></DialogSurface></Dialog>
  </div>;
}
