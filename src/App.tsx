import { useEffect, useMemo, useRef, useState } from 'react';
import { useInfiniteQuery, useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Button, Dialog, DialogActions, DialogBody, DialogContent, DialogSurface, DialogTitle, Field, Input, Spinner, Switch } from '@fluentui/react-components';
import { Add24Regular, Alert24Regular, ArrowSync24Regular, Attach24Regular, Chat24Regular, ChevronLeft24Regular, ChevronRight24Regular, Delete24Regular, Drafts24Regular, Folder24Regular, Important24Regular, Mail24Regular, MailUnread24Regular, People24Regular, Search24Regular, Send24Regular, Settings24Regular, Star24Regular, Tag24Regular, Warning24Regular, WeatherMoon24Regular, WeatherSunny24Regular } from '@fluentui/react-icons';
import { prepareMailHtml } from './lib/safeMailHtml';
import { api, downloadAttachment, isDesktop, type Filter, type Message } from './lib/api';
import { useUiStore } from './lib/uiStore';
import { AddAccount } from './components/AddAccount';
import { SettingsDialog } from './components/SettingsDialog';
import brandIcon from './assets/mailspace-icon.png';
import { updateProviderInBackground } from './lib/providers';

type View = 'all' | 'unread' | 'flagged' | 'attachments';
const PAGE_SIZE = 50;
const dateLabel = (value: string) => value ? new Date(value).toLocaleString('en-US', { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' }) : '';
const errorText = (error: unknown) => error instanceof Error ? error.message : String(error);
const gmailLabelInfo = (id: string, name: string) => {
  switch (id) {
    case 'INBOX': return { title: 'Inbox', icon: <Mail24Regular/> };
    case 'SENT': return { title: 'Sent', icon: <Send24Regular/> };
    case 'DRAFT': return { title: 'Drafts', icon: <Drafts24Regular/> };
    case 'TRASH': return { title: 'Trash', icon: <Delete24Regular/> };
    case 'SPAM': return { title: 'Spam', icon: <Warning24Regular/> };
    case 'STARRED': return { title: 'Starred', icon: <Star24Regular/> };
    case 'IMPORTANT': return { title: 'Important', icon: <Important24Regular/> };
    case 'UNREAD': return { title: 'Unread', icon: <MailUnread24Regular/> };
    case 'CHAT': return { title: 'Chats', icon: <Chat24Regular/> };
    case 'CATEGORY_FORUMS': return { title: 'Forums', icon: <Chat24Regular/> };
    case 'CATEGORY_PERSONAL': return { title: 'Personal', icon: <People24Regular/> };
    case 'CATEGORY_PROMOTIONS': return { title: 'Promotions', icon: <Tag24Regular/> };
    case 'CATEGORY_SOCIAL': return { title: 'Social', icon: <People24Regular/> };
    case 'CATEGORY_UPDATES': return { title: 'Updates', icon: <Alert24Regular/> };
    case 'YELLOW_STAR': return { title: 'Yellow star', icon: <Star24Regular/> };
    default: return { title: name, icon: <Folder24Regular/> };
  }
};

export default function App({ dark, toggleTheme }: { dark: boolean; toggleTheme: () => void }) {
  const queryClient=useQueryClient();
  const [view,setView]=useState<View>('all'); const [accountId,setAccountId]=useState<string>();
  const [labelId,setLabelId]=useState<string>();
  const [search,setSearch]=useState(''); const [selected,setSelected]=useState<number>(); const [addOpen,setAddOpen]=useState(false); const [settingsOpen,setSettingsOpen]=useState(false);
  const [remoteSearch,setRemoteSearch]=useState('');
  const [deleteId,setDeleteId]=useState<string>(); const [reconnectId,setReconnectId]=useState<string>(); const [reconnectPassword,setReconnectPassword]=useState(''); const [purge,setPurge]=useState(false); const [headers,setHeaders]=useState(false);
  const [externalLink,setExternalLink]=useState<{url:string;host:string}>();
  const leftOpen=useUiStore(s=>s.leftOpen); const setLeftOpen=useUiStore(s=>s.setLeftOpen);
  const rightOpen=useUiStore(s=>s.rightOpen); const setRightOpen=useUiStore(s=>s.setRightOpen);
  const syncLimit=useUiStore(s=>s.syncLimit);
  const messageListRef=useRef<HTMLDivElement>(null);
  const loadMoreRef=useRef<HTMLDivElement>(null);
  const accounts=useQuery({queryKey:['accounts'],queryFn:api.accounts,enabled:isDesktop});
  const selectedAccount=accounts.data?.find(account=>account.id===accountId);
  useEffect(()=>{const timer=window.setTimeout(()=>setRemoteSearch(search),350);return()=>window.clearTimeout(timer)},[search]);
  const gmailLabels=useQuery({queryKey:['gmail-labels',accountId],queryFn:()=>api.gmailLabels(accountId!),enabled:isDesktop&&!!accountId&&selectedAccount?.authType==='google'});
  const selectedLabel=labelId?gmailLabels.data?.find(label=>label.id===labelId):undefined;
  const listTitle=labelId?(selectedLabel?gmailLabelInfo(selectedLabel.id,selectedLabel.name).title:'Mail'):accountId?selectedAccount?.name:view==='all'?'All inboxes':view[0].toUpperCase()+view.slice(1);
  useEffect(() => { accounts.data?.forEach(account => { void updateProviderInBackground(account.email); }); }, [accounts.data]);
  const effectiveSearch=selectedAccount?.authType==='google'?remoteSearch:search;
  const filter:Omit<Filter,'offset'>=useMemo(() => ({accountId,labelId,unreadOnly:view==='unread',attachmentsOnly:view==='attachments',flaggedOnly:view==='flagged',query:effectiveSearch,limit:PAGE_SIZE}),[accountId,labelId,view,effectiveSearch]);
  const messages=useInfiniteQuery({
    queryKey:['messages',filter],
    queryFn:({pageParam})=>selectedAccount?.authType==='google'&&accountId&&effectiveSearch.trim()
      ? api.searchGmail(accountId,effectiveSearch,labelId,pageParam,PAGE_SIZE)
      : api.messages({...filter,offset:pageParam}),
    initialPageParam:0,
    getNextPageParam:(lastPage,allPages)=>lastPage.length===PAGE_SIZE?allPages.length*PAGE_SIZE:undefined,
    enabled:isDesktop,
  });
  const detail=useQuery({queryKey:['detail',selected],queryFn:()=>api.messageDetail(selected!),enabled:isDesktop && !!selected});
  const canChangeFlags=!!accounts.data?.find(a=>a.id===detail.data?.summary.accountId&&a.enabled&&a.authType!=='google');
  const refresh=async()=>{ await Promise.all([queryClient.invalidateQueries({queryKey:['accounts']}),queryClient.invalidateQueries({queryKey:['messages']}),queryClient.invalidateQueries({queryKey:['gmail-labels']})]); };
  const sync=useMutation({mutationFn:async(id:string)=>api.syncAccount(id,syncLimit),onSuccess:refresh});
  const remove=useMutation({mutationFn:async()=>api.deleteAccount(deleteId!,purge),onSuccess:()=>{setDeleteId(undefined);setSelected(undefined);refresh();}});
  const reconnect=useMutation({mutationFn:async()=>api.reconnectAccount(reconnectId!,reconnectPassword),onSuccess:()=>{const id=reconnectId!;setReconnectId(undefined);setReconnectPassword('');refresh();sync.mutate(id);}});
  const googleReconnect=useMutation({mutationFn:api.reconnectGoogleAccount,onSuccess:(_,id)=>{refresh();sync.mutate(id);}});
  const attachment=useMutation({mutationFn:async(index:number)=>api.attachment(selected!,index),onSuccess:([filename,mime,encoded])=>downloadAttachment(filename,mime,encoded)});
  const openLink=useMutation({mutationFn:api.openExternalUrl,onSuccess:()=>setExternalLink(undefined)});
  const flagUpdate=useMutation({mutationFn:async(args:{flag:'seen'|'flagged';enabled:boolean})=>api.setMessageFlag(selected!,args.flag,args.enabled),onSuccess:()=>{refresh();queryClient.invalidateQueries({queryKey:['detail',selected]});}});
  const chooseView=(next:View)=>{setView(next);setAccountId(undefined);setLabelId(undefined);setSelected(undefined);};
  const chooseAccount=(id:string)=>{setView('all');setAccountId(id);setLabelId(undefined);setSelected(undefined);};
  const chooseLabel=(id:string)=>{setLabelId(id);setSelected(undefined);};
  const unreadTotal=accounts.data?.reduce((sum,a)=>sum+a.unread,0) ?? 0;
  const items=useMemo(()=>{
    const seen=new Set<number>();
    return (messages.data?.pages.flat()??[]).filter(message=>{
      if(seen.has(message.id)) return false;
      seen.add(message.id);
      return true;
    });
  },[messages.data]);
  useEffect(()=>{if(messageListRef.current) messageListRef.current.scrollTop=0;},[filter]);
  useEffect(()=>{
    const root=messageListRef.current;
    const marker=loadMoreRef.current;
    if(!isDesktop||!root||!marker||!messages.hasNextPage||messages.isFetchingNextPage||messages.isFetchNextPageError) return;
    const observer=new IntersectionObserver(entries=>{
      if(entries[0]?.isIntersecting) void messages.fetchNextPage();
    },{root,rootMargin:'0px 0px 240px 0px'});
    observer.observe(marker);
    return()=>observer.disconnect();
  },[items.length,messages.hasNextPage,messages.isFetchingNextPage,messages.isFetchNextPageError,messages.fetchNextPage]);
  const selectRelative=(step:number)=>{const index=items.findIndex(m=>m.id===selected);const next=items[index+step];if(next)setSelected(next.id);};
  const mailHtml=useMemo(()=>prepareMailHtml(detail.data?.html??''),[detail.data?.html]);
  const documentHtml=`<!doctype html><meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; img-src data:; form-action 'none'; base-uri 'none'"><style>html{scrollbar-width:thin;scrollbar-color:#aeb8c6 transparent}html::-webkit-scrollbar{width:8px;height:8px}html::-webkit-scrollbar-thumb{background:#aeb8c6;border:2px solid white;border-radius:999px}html::-webkit-scrollbar-track{background:transparent}body{font:14px/1.6 Segoe UI, sans-serif;color:#243044;padding:8px}</style>${mailHtml.html}`;

  return <div className="app-shell">
    <div className="titlebar"><img className="brand-mark" src={brandIcon} alt=""/><strong>MailSpace</strong><span className="tagline">All your mail, one workspace</span><div className="title-actions"><Button icon={<Settings24Regular/>} appearance="subtle" aria-label="Settings" onClick={()=>setSettingsOpen(true)}/><Button icon={dark?<WeatherSunny24Regular/>:<WeatherMoon24Regular/>} appearance="subtle" aria-label="Toggle theme" onClick={toggleTheme}/></div></div>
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
          <div className="account-actions"><Button size="small" appearance="subtle" icon={<ArrowSync24Regular/>} aria-label={a.enabled&&a.status!=='error'?`Sync ${a.email}`:`Reconnect ${a.email}`} onClick={()=>a.authType==='google'&&(!a.enabled||a.status==='error')?googleReconnect.mutate(a.id):a.enabled?sync.mutate(a.id):setReconnectId(a.id)} disabled={sync.isPending||googleReconnect.isPending}/><Button size="small" appearance="subtle" icon={<Delete24Regular/>} aria-label={`Remove ${a.email}`} onClick={()=>setDeleteId(a.id)}/></div>
        </div>)}</div>
        {selectedAccount?.authType==='google'&&<><div className="section-label">GMAIL LABELS</div><nav aria-label="Gmail labels" className="nav-group">{gmailLabels.data?.map(label=>{const info=gmailLabelInfo(label.id,label.name);return <button key={label.id} className={`nav-item ${labelId===label.id?'active':''}`} onClick={()=>chooseLabel(label.id)} title={info.title}>{info.icon}<span className="label-text">{info.title}</span></button>;})}</nav></>}
      </aside>}
      <section className="list-panel">
        <div className="list-head"><div className="heading-line">{!leftOpen&&<Button appearance="subtle" icon={<ChevronRight24Regular/>} aria-label="Show navigation" onClick={()=>setLeftOpen(true)}/>}<div><div className="eyebrow">YOUR MAIL</div><h1>{listTitle}</h1></div></div><Button appearance="subtle" icon={<ArrowSync24Regular/>} aria-label="Sync all accounts" onClick={()=>accounts.data?.filter(a=>a.enabled).forEach(a=>sync.mutate(a.id))} disabled={!accounts.data?.length||sync.isPending}/></div>
        <div className="search-box"><Search24Regular/><Input appearance="underline" placeholder="Search sender or subject" value={search} onChange={(_,d)=>setSearch(d.value)} aria-label="Search mail"/></div>
        {!isDesktop && <div className="notice">Open MailSpace as a desktop app to connect and read IMAP accounts.</div>}
        {sync.isError&&<div className="notice error" role="alert">{errorText(sync.error)}</div>}
        {googleReconnect.isError&&<div className="notice error" role="alert">{errorText(googleReconnect.error)}</div>}
        {messages.isError&&<div className="notice error" role="alert">{errorText(messages.error)}</div>}
        <div className="message-list" ref={messageListRef}>{messages.isLoading&&isDesktop?<div className="centered"><Spinner label="Loading mail"/></div>:items.length?items.map((m:Message)=><button key={m.id} className={`message-row ${selected===m.id?'selected':''} ${!m.isRead?'unread':''}`} onClick={()=>{setSelected(m.id);setRightOpen(true);}}>
          <span className="sender-avatar">{m.sender.slice(0,1).toUpperCase()||'@'}</span><span className="message-main"><span className="message-top"><strong>{m.sender||'Unknown sender'}</strong><time>{dateLabel(m.date)}</time></span><span className="subject-line">{m.subject||'(no subject)'}</span><span className="snippet-line">{m.snippet||m.accountEmail}</span></span><span className="message-badges">{m.hasAttachments&&<Attach24Regular/>}{m.flagged&&<Star24Regular/>}{!m.isRead&&<i/>}</span>
        </button>):<div className="empty-state"><div className="empty-icon"><Mail24Regular/></div><h2>{accounts.data?.length?'No messages found':'Your inboxes, together'}</h2><p>{accounts.data?.length?'Try another search or sync an account.':'Connect your first email account to see everything in one place.'}</p>{isDesktop&&!accounts.data?.length&&<Button appearance="primary" onClick={()=>setAddOpen(true)}>Add account</Button>}</div>}
          {items.length>0&&<><div ref={loadMoreRef} className="load-more-marker" aria-hidden="true"/>{messages.isFetchingNextPage&&<div className="load-more-status" role="status"><Spinner size="tiny" label="Loading more mail"/></div>}{messages.isFetchNextPageError&&<div className="load-more-status" role="alert"><Button size="small" onClick={()=>void messages.fetchNextPage()}>Retry loading mail</Button></div>}</>}
        </div>
      </section>
      {rightOpen&&<main className="reader-panel">{selected ? <>{detail.isLoading?<div className="centered"><Spinner label="Loading message"/></div>:detail.isError?<div className="notice error" role="alert">{errorText(detail.error)}</div>:detail.data&&<>
        <div className="reader-toolbar"><span>MESSAGE</span><div><Button appearance="subtle" icon={<ChevronLeft24Regular/>} aria-label="Previous message" onClick={()=>selectRelative(-1)}/><Button appearance="subtle" icon={<ChevronRight24Regular/>} aria-label="Next message" onClick={()=>selectRelative(1)}/><Button appearance="subtle" icon={<ChevronRight24Regular/>} aria-label="Hide reader" onClick={()=>setRightOpen(false)}/></div></div>
        <div className="reader-content"><h2>{detail.data.summary.subject||'(no subject)'}</h2><div className="sender-card"><span className="sender-avatar large">{detail.data.from.slice(0,1).toUpperCase()}</span><div><strong>{detail.data.from}</strong><small>To: {detail.data.to}</small></div><time>{dateLabel(detail.data.summary.date)}</time></div>
          <div className="reader-quick-actions"><Button size="small" appearance="subtle" disabled={flagUpdate.isPending||!canChangeFlags} onClick={()=>flagUpdate.mutate({flag:'seen',enabled:!detail.data!.summary.isRead})}>{detail.data.summary.isRead?'Mark unread':'Mark read'}</Button><Button size="small" appearance="subtle" icon={<Star24Regular/>} disabled={flagUpdate.isPending||!canChangeFlags} onClick={()=>flagUpdate.mutate({flag:'flagged',enabled:!detail.data!.summary.flagged})}>{detail.data.summary.flagged?'Unflag':'Flag'}</Button>{!canChangeFlags&&accounts.data?.find(a=>a.id===detail.data?.summary.accountId)?.authType==='google'&&<small>Gmail is connected with read-only access.</small>}</div>
          {flagUpdate.isError&&<p className="error" role="alert">{errorText(flagUpdate.error)}</p>}
          {detail.data.html?<><iframe title="Sanitized email body" sandbox="" referrerPolicy="no-referrer" srcDoc={documentHtml} className="email-frame"/>{mailHtml.links.length>0&&<div className="external-links"><strong>Links in this message</strong>{mailHtml.links.map((link,index)=><Button key={`${link.url}-${index}`} size="small" onClick={()=>setExternalLink(link)}>{link.host}</Button>)}</div>}</>:<div className="plain-body">{detail.data.text||'This message has no readable text body.'}</div>}
          {!!detail.data.attachments.length&&<div className="attachments"><h3>Attachments ({detail.data.attachments.length})</h3>{detail.data.attachments.map(file=><button key={file.index} onClick={()=>attachment.mutate(file.index)} disabled={attachment.isPending}><Attach24Regular/><span>{file.filename}<small>{Math.round(file.size/1024)} KB</small></span><span>Download</span></button>)}</div>}
          <Button appearance="subtle" onClick={()=>setHeaders(!headers)}>{headers?'Hide':'Show'} technical headers</Button>{headers&&<pre className="headers">{detail.data.headers}</pre>}
        </div></>}</>:<div className="reader-empty"><div className="reader-art"><Mail24Regular/></div><h2>Nothing selected</h2><p>Choose an email to read it here.</p><Button appearance="subtle" onClick={()=>setRightOpen(false)}>Hide reading pane</Button></div>}</main>}
      {!rightOpen&&<button className="show-reader" onClick={()=>setRightOpen(true)} aria-label="Show reading pane"><ChevronLeft24Regular/></button>}
    </div>
    <AddAccount open={addOpen} close={()=>setAddOpen(false)} added={id=>{refresh();sync.mutate(id);}}/>
    <SettingsDialog open={settingsOpen} close={()=>setSettingsOpen(false)}/>
    <Dialog open={!!deleteId} onOpenChange={(_,d)=>{if(!d.open)setDeleteId(undefined)}}><DialogSurface><DialogBody><DialogTitle>{purge?'Delete account?':'Disconnect account?'}</DialogTitle><DialogContent><p>{purge?'The account and its local messages will be deleted.':'The connection and saved credential will be removed. Cached message listings remain available.'}</p><Switch checked={purge} onChange={(_,d)=>setPurge(d.checked)} label="Also delete locally saved mail"/>{remove.isError&&<p className="error">{errorText(remove.error)}</p>}</DialogContent><DialogActions><Button onClick={()=>setDeleteId(undefined)}>Cancel</Button><Button appearance="primary" onClick={()=>remove.mutate()} disabled={remove.isPending}>{purge?'Delete':'Disconnect'}</Button></DialogActions></DialogBody></DialogSurface></Dialog>
    <Dialog open={!!reconnectId} onOpenChange={(_,d)=>{if(!d.open)setReconnectId(undefined)}}><DialogSurface><DialogBody><DialogTitle>Reconnect account</DialogTitle><DialogContent className="form-grid"><p className="muted">Enter the password or app password for this mailbox.</p><Field label="Password" required><Input type="password" value={reconnectPassword} onChange={(_,d)=>setReconnectPassword(d.value)}/></Field>{reconnect.isError&&<p className="error" role="alert">{errorText(reconnect.error)}</p>}</DialogContent><DialogActions><Button onClick={()=>setReconnectId(undefined)}>Cancel</Button><Button appearance="primary" disabled={reconnect.isPending||!reconnectPassword} onClick={()=>reconnect.mutate()}>Reconnect</Button></DialogActions></DialogBody></DialogSurface></Dialog>
    <Dialog open={!!externalLink} onOpenChange={(_,d)=>{if(!d.open)setExternalLink(undefined)}}><DialogSurface><DialogBody><DialogTitle>Open external link?</DialogTitle><DialogContent><p>This link opens in your browser. Check the destination before continuing.</p><p><strong>Domain:</strong> {externalLink?.host}</p><p className="external-url">{externalLink?.url}</p>{openLink.isError&&<p className="error" role="alert">{errorText(openLink.error)}</p>}</DialogContent><DialogActions><Button onClick={()=>setExternalLink(undefined)}>Cancel</Button><Button appearance="primary" disabled={openLink.isPending} onClick={()=>externalLink&&openLink.mutate(externalLink.url)}>Open in browser</Button></DialogActions></DialogBody></DialogSurface></Dialog>
  </div>;
}
