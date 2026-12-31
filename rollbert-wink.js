// Eye coordinates are in a 4x close-up of the 320×160 region at (770,188).
// Each lid follows its own arc over the iris. The two edges meet on the same curve.
function wink(ctx, portrait, seconds) {
  const smooth = (a,b) => {
    const q = Math.min(1,Math.max(0,(seconds-a)/(b-a)));
    return q*q*(3-2*q);
  };
  const close = smooth(.35,.485) - smooth(.64,.87);
  const squeeze = smooth(.39,.53) - smooth(.60,.92);
  const lift = smooth(0,.27) - smooth(.27,.47) +
               .52*(smooth(.67,.91)-smooth(.91,1.22));
  if (!close && !lift && !squeeze) return;
  ctx.save();
  ctx.translate(770,188);
  ctx.scale(.25,.25);
  ctx.lineCap='round';
  function gradient(x,y,x2,y2,colors) {
    const g=ctx.createLinearGradient(x,y,x2,y2);
    for(const [p,color] of colors) g.addColorStop(p,color);
    return g;
  }
  function line(path,color,width) {
    ctx.lineWidth=width;
    ctx.strokeStyle=color;
    ctx.stroke(new Path2D(path));
  }

  // Pivot the painted brow at the bridge of the nose. The skin below it
  // catches the light first, then falls into shadow as the eye squeezes shut.
  const arch=new Path2D('M126 304 Q131 143 245 99 L180 94 Q294 -13 497 139 L502 132 Q535 162 576 226 L628 289 L613 213 L688 330 L679 285 L707 334 L722 284 Q775 408 675 434 Q589 397 478 291 C319 137 205 165 126 304Z');
  const angle=.042*lift-.024*squeeze;
  if(Math.abs(angle)>.0001) {
    ctx.save();
    ctx.fillStyle=angle>0
      ? gradient(235,112,540,360,[[0,'#432209'],[.3,'#875711'],[.7,'#59350b'],[1,'#271004']])
      : gradient(281,114,556,220,[[0,'#36140d'],[.5,'#613210'],[1,'#b47814']]);
    ctx.fill(arch);
    ctx.translate(677,405);
    ctx.rotate(angle);
    ctx.translate(-677,-405);
    ctx.clip(arch);
    const scale = (portrait.videoWidth || portrait.width) / 1536;
    ctx.drawImage(portrait,770*scale,188*scale,320*scale,160*scale,0,0,1280,640);
    ctx.restore();
  }
  if(close>0) {
    const blend=(open,shut)=>open+(shut-open)*close;
    const top=blend(315,394-18*squeeze);
    const lower=blend(473,394-18*squeeze);
    const start=blend(406,404-10*squeeze);
    const inner=blend(506,498-5*squeeze);
    const left=blend(244,218);
    const upperEdge='M'+left+' '+start+' C295 '+blend(403,370-14*squeeze)+' 302 '+top+' 393 '+top+
                    ' C487 '+top+' 557 '+blend(391,434-8*squeeze)+' 596 '+inner;
    const lowerEdge='M'+left+' '+start+' C295 '+blend(446,370-14*squeeze)+' 302 '+lower+' 393 '+lower+
                    ' C487 '+lower+' 557 '+blend(499,434-8*squeeze)+' 596 '+inner;
    const upper= new Path2D(upperEdge+' Q556 347 457 302 Q321 251 218 384Z');
    const bottom=new Path2D(lowerEdge+' Q504 569 374 518 Q288 494 206 420Z');
    const shade=gradient(212,402,601,445,[[0,'#442308'],[.18,'#825006'],[.42,'#b97d12'],[.66,'#bd8319'],[.88,'#79420a'],[1,'#3c1905']]);
    ctx.save();
    ctx.globalAlpha=Math.min(1,close*5);
    ctx.fillStyle=shade;
    ctx.fill(upper);
    ctx.save();
    ctx.clip(upper);
    const highlight=ctx.createRadialGradient(386,340,2,386,340,160);
    highlight.addColorStop(0,'#ffe162cd');
    highlight.addColorStop(.6,'#efbb344a');
    highlight.addColorStop(1,'#a86a0a00');
    ctx.fillStyle=highlight;
    ctx.fillRect(206,264,419,257);
    line(upperEdge,'#5b290859',48);
    line(upperEdge,'#ffca4b7d',29);
    line('M236 392 Q370 214 548 384','#4a2504ad',12);
    line('M278 359 Q380 272 461 328','#ffe36966',5);
    ctx.restore();
    ctx.fillStyle=gradient(385,369,360,523,[[0,'#774408'],[.25,'#c38b1d'],[.55,'#d6ac2c'],[1,'#84600e']]);
    ctx.fill(bottom);
    ctx.save();
    ctx.clip(bottom);
    line(lowerEdge,'#f9d744b3',52);
    line(lowerEdge,'#50310b66',32);
    line(lowerEdge,'#351205',12);
    line('M225 416 Q322 444 413 452 T563 502','#9e630d55',11);
    line('M255 438 Q368 464 438 485','#ffdb5b55',6);
    ctx.restore();
    // The upper lash casts a shadow over the lower lid and iris.
    line(upperEdge,'#5425008c',27);
    line(upperEdge,'#240e03',17);
    line(upperEdge,'#120704',8);
    ctx.restore();

    ctx.save();
    ctx.globalAlpha=squeeze;
    line('M156 388 Q206 397 255 387 Q297 375 337 376','#351401',11);
    line('M111 473 Q186 408 250 402 Q296 401 335 425','#704003',8);
    line('M150 474 Q225 421 303 456','#ffda43',7);
    line('M267 465 C382 490 460 548 578 515','#775407',8);
    line('M292 481 Q371 517 431 523','#ffe159',6);
    ctx.restore();
  }
  ctx.restore();
}
